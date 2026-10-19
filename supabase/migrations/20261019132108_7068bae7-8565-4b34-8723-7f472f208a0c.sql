CREATE TABLE public.engine_release_policy (id boolean PRIMARY KEY DEFAULT true, expected_release text NOT NULL, updated_at timestamptz NOT NULL DEFAULT now());
GRANT ALL ON public.engine_release_policy TO service_role;
ALTER TABLE public.engine_release_policy ENABLE ROW LEVEL SECURITY;
INSERT INTO public.engine_release_policy(id,expected_release) VALUES(true,'3d035cc4e48e398bad0eda7635e9364695ceb5d00a3bf3a76301117185e330a9');
CREATE TABLE public.engine_workers (worker text PRIMARY KEY, release text NOT NULL, version text NOT NULL, created_at timestamptz NOT NULL DEFAULT now(), updated_at timestamptz NOT NULL DEFAULT now());
GRANT ALL ON public.engine_workers TO service_role;
ALTER TABLE public.engine_workers ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.builds ADD COLUMN engine_release text;
CREATE OR REPLACE FUNCTION public.register_engine_worker(_worker text,_release text,_version text) RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
 INSERT INTO public.engine_workers(worker,release,version) VALUES(_worker,_release,_version) ON CONFLICT(worker) DO UPDATE SET release=excluded.release,version=excluded.version,updated_at=now();
 RETURN EXISTS(SELECT 1 FROM public.engine_release_policy WHERE id=true AND expected_release=_release);
END $$;
REVOKE ALL ON FUNCTION public.register_engine_worker(text,text,text) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.register_engine_worker(text,text,text) TO service_role;
CREATE OR REPLACE FUNCTION public.guard_engine_claim() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
 IF NEW.status='running' AND (TG_OP='INSERT' OR OLD.status IS DISTINCT FROM 'running') THEN
  IF current_setting('sailor.claim_release',true) IS DISTINCT FROM NEW.engine_release OR NEW.engine_release IS NULL OR NOT EXISTS(SELECT 1 FROM public.engine_release_policy p JOIN public.engine_workers w ON w.release=p.expected_release WHERE p.id=true AND w.worker=NEW.worker AND w.release=NEW.engine_release AND w.updated_at>now()-interval '1 minute') THEN
   RAISE EXCEPTION 'ENGINE_DEPLOYMENT_BLOCKED: deploy the approved latest engine source';
  END IF;
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER builds_engine_claim BEFORE INSERT OR UPDATE ON public.builds FOR EACH ROW EXECUTE FUNCTION public.guard_engine_claim();
CREATE OR REPLACE FUNCTION public.claim_engine_build(_build uuid,_worker text,_release text) RETURNS SETOF public.builds LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
 IF NOT EXISTS(SELECT 1 FROM public.engine_release_policy p JOIN public.engine_workers w ON w.release=p.expected_release WHERE p.id=true AND w.worker=_worker AND w.release=_release AND w.updated_at>now()-interval '1 minute') THEN RAISE EXCEPTION 'ENGINE_DEPLOYMENT_BLOCKED'; END IF;
 PERFORM set_config('sailor.claim_release',_release,true);
 RETURN QUERY UPDATE public.builds SET status='running',started_at=now(),heartbeat_at=now(),worker=_worker,engine_release=_release WHERE id=_build AND status='queued' AND NOT stop_requested RETURNING *;
END $$;
REVOKE ALL ON FUNCTION public.claim_engine_build(uuid,text,text) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.claim_engine_build(uuid,text,text) TO service_role;
CREATE OR REPLACE FUNCTION public.guard_engine_paid_call() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
 IF NOT EXISTS(SELECT 1 FROM public.builds b JOIN public.engine_release_policy p ON p.expected_release=b.engine_release JOIN public.engine_workers w ON w.worker=b.worker AND w.release=b.engine_release WHERE b.id=NEW.build_id AND b.status='running' AND NOT b.stop_requested AND p.id=true AND w.updated_at>now()-interval '1 minute') THEN
  RAISE EXCEPTION 'ENGINE_PAID_CALL_BLOCKED: stopped build or unapproved deployment';
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER meter_engine_guard BEFORE INSERT ON public.meter_holds FOR EACH ROW EXECUTE FUNCTION public.guard_engine_paid_call();
UPDATE public.builds SET status='paused',paused_at=now(),stop_requested=true,error='Stopped for verified engine deployment. Saved checkpoint preserved.' WHERE game_id='7fec79d2-399b-4fdc-bf63-f3b3ea041912' AND status IN ('running','queued');