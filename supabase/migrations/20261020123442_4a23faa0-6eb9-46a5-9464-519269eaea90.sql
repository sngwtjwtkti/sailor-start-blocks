-- Transactional live regression: all probe rows roll back; no provider is called.
DO $$
DECLARE owner uuid; game uuid:=gen_random_uuid(); build uuid:=gen_random_uuid(); release text; n integer;
BEGIN
  SELECT owner_id INTO owner FROM public.games LIMIT 1;
  SELECT expected_release INTO release FROM public.engine_release_policy WHERE id=true;
  BEGIN
    INSERT INTO public.games(id,owner_id,title,prompt) VALUES(game,owner,'Event regression','Regression only');
    INSERT INTO public.builds(id,game_id,owner_id,status,request) VALUES(build,game,owner,'paused','Regression only');
    UPDATE public.builds SET status='queued' WHERE id=build;
    PERFORM public.register_engine_worker('event-regression',release,'test');
    PERFORM public.claim_engine_build(build,'event-regression',release);
    UPDATE public.builds SET status='queued',requeues=requeues+1 WHERE id=build AND status='running' AND worker='event-regression';
    SELECT count(*) INTO n FROM public.build_events WHERE build_id=build AND kind='engine_restart';
    IF n<>1 THEN RAISE EXCEPTION 'Restart winner must produce exactly one event'; END IF;
    UPDATE public.builds SET status='queued',requeues=requeues+1 WHERE id=build AND status='running' AND worker='lost-worker';
    SELECT count(*) INTO n FROM public.build_events WHERE build_id=build AND kind='engine_restart';
    IF n<>1 THEN RAISE EXCEPTION 'Losing worker must not produce an event'; END IF;
    PERFORM public.claim_engine_build(build,'event-regression',release);
    IF NOT public.record_checkpoint_recovery(build,'event-regression','saved/exact.json',build,3,31,80634) THEN RAISE EXCEPTION 'Recovery was not recorded'; END IF;
    IF public.record_checkpoint_recovery(build,'lost-worker','wrong.json',build,1,1,1) THEN RAISE EXCEPTION 'Losing worker recorded recovery'; END IF;
    SELECT count(*) INTO n FROM public.build_events WHERE build_id=build AND kind='checkpoint_recovered' AND checkpoint_path='saved/exact.json' AND checkpoint_round=3 AND checkpoint_parts=31 AND checkpoint_bytes=80634;
    IF n<>1 THEN RAISE EXCEPTION 'Exact checkpoint provenance missing'; END IF;
    UPDATE public.builds SET status='queued',checkpoint_path='saved/exact.json' WHERE id=build AND worker='event-regression' AND status='running';
    SELECT count(*) INTO n FROM public.build_events WHERE build_id=build AND kind='worker_handoff' AND checkpoint_path='saved/exact.json';
    IF n<>1 THEN RAISE EXCEPTION 'Handoff must be atomic with its checkpoint event'; END IF;
    RAISE EXCEPTION USING ERRCODE='ZX001',MESSAGE='Roll back regression rows';
  EXCEPTION WHEN SQLSTATE 'ZX001' THEN NULL;
  END;
END $$;