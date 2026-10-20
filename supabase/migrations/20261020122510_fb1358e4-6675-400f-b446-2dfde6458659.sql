CREATE TABLE public.game_addresses (slug text PRIMARY KEY, created_at timestamptz NOT NULL DEFAULT now());
GRANT SELECT ON public.game_addresses TO authenticated;
GRANT ALL ON public.game_addresses TO service_role;
ALTER TABLE public.game_addresses ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Creators read reserved address names" ON public.game_addresses FOR SELECT TO authenticated USING (true);
ALTER TABLE public.game_addresses REPLICA IDENTITY FULL;
ALTER PUBLICATION supabase_realtime ADD TABLE public.game_addresses;

CREATE OR REPLACE FUNCTION public.assign_game_slug() RETURNS trigger LANGUAGE plpgsql SET search_path=public AS $$
DECLARE candidate text;
BEGIN
 NEW.slug := nullif(lower(trim(NEW.slug)), '');
 IF NEW.slug IS NULL THEN
  LOOP
   candidate := substr(replace(gen_random_uuid()::text,'-',''),1,6);
   PERFORM pg_advisory_xact_lock(hashtextextended('game-address:'||candidate,0));
   IF NOT EXISTS(SELECT 1 FROM public.games WHERE slug=candidate AND id<>NEW.id) THEN NEW.slug:=candidate; EXIT; END IF;
  END LOOP;
 ELSE
  PERFORM pg_advisory_xact_lock(hashtextextended('game-address:'||NEW.slug,0));
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER games_assign_slug BEFORE INSERT OR UPDATE OF slug ON public.games FOR EACH ROW EXECUTE FUNCTION public.assign_game_slug();
UPDATE public.games SET slug=NULL WHERE slug IS NULL;
INSERT INTO public.game_addresses(slug) SELECT slug FROM public.games WHERE slug IS NOT NULL ON CONFLICT DO NOTHING;
CREATE OR REPLACE FUNCTION public.sync_game_address() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
 IF TG_OP='DELETE' THEN DELETE FROM public.game_addresses WHERE slug=OLD.slug; RETURN OLD; END IF;
 IF TG_OP='UPDATE' AND OLD.slug IS DISTINCT FROM NEW.slug THEN DELETE FROM public.game_addresses WHERE slug=OLD.slug; END IF;
 IF TG_OP='INSERT' OR OLD.slug IS DISTINCT FROM NEW.slug THEN INSERT INTO public.game_addresses(slug) VALUES(NEW.slug) ON CONFLICT DO NOTHING; END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER games_address_directory AFTER INSERT OR UPDATE OF slug OR DELETE ON public.games FOR EACH ROW EXECUTE FUNCTION public.sync_game_address();
CREATE OR REPLACE FUNCTION public.game_slug_available(_slug text, _game uuid) RETURNS boolean LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path=public AS $$
DECLARE s text:=lower(trim(_slug));
BEGIN
 IF auth.uid() IS NULL OR NOT EXISTS(SELECT 1 FROM public.games WHERE id=_game AND owner_id=auth.uid()) THEN RAISE EXCEPTION 'Not your game'; END IF;
 IF s !~ '^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$' OR s IN ('www','api','app','play','admin','domains','mail') THEN RETURN false; END IF;
 RETURN NOT EXISTS(SELECT 1 FROM public.games WHERE slug=s AND id<>_game);
END $$;
REVOKE ALL ON FUNCTION public.game_slug_available(text,uuid) FROM PUBLIC,anon;
GRANT EXECUTE ON FUNCTION public.game_slug_available(text,uuid) TO authenticated,service_role;

CREATE TABLE public.build_events (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(), build_id uuid NOT NULL REFERENCES public.builds(id) ON DELETE CASCADE,
 kind text NOT NULL, worker text, previous_worker text, checkpoint_path text, source_build_id uuid,
 checkpoint_round integer, checkpoint_parts integer, checkpoint_bytes bigint, details jsonb NOT NULL DEFAULT '{}'::jsonb,
 created_at timestamptz NOT NULL DEFAULT now()
);
GRANT SELECT ON public.build_events TO authenticated;
GRANT ALL ON public.build_events TO service_role;
ALTER TABLE public.build_events ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Owners read their build events" ON public.build_events FOR SELECT TO authenticated USING (EXISTS(SELECT 1 FROM public.builds b WHERE b.id=build_id AND b.owner_id=(SELECT auth.uid())));
CREATE INDEX build_events_build_time ON public.build_events(build_id,created_at);
ALTER PUBLICATION supabase_realtime ADD TABLE public.build_events;
CREATE OR REPLACE FUNCTION public.record_build_transition() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
DECLARE k text;
BEGIN
 IF OLD.status='running' AND NEW.status='queued' THEN
  k:=CASE WHEN NEW.requeues>OLD.requeues THEN 'engine_restart' ELSE 'worker_handoff' END;
 ELSIF OLD.status IN ('paused','failed') AND NEW.status='queued' THEN k:='resume_requested';
 ELSIF OLD.status='queued' AND NEW.status='running' THEN k:='worker_started';
 ELSE RETURN NEW; END IF;
 INSERT INTO public.build_events(build_id,kind,worker,previous_worker,checkpoint_path,details)
 VALUES(NEW.id,k,NEW.worker,OLD.worker,NEW.checkpoint_path,jsonb_build_object('requeues',NEW.requeues,'engine_release',NEW.engine_release));
 RETURN NEW;
END $$;
CREATE TRIGGER builds_record_transition AFTER UPDATE OF status ON public.builds FOR EACH ROW EXECUTE FUNCTION public.record_build_transition();
CREATE OR REPLACE FUNCTION public.record_checkpoint_recovery(_build uuid,_worker text,_path text,_source uuid,_round integer,_parts integer,_bytes bigint) RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
 PERFORM 1 FROM public.builds WHERE id=_build AND worker=_worker AND status='running' AND NOT stop_requested FOR SHARE;
 IF NOT FOUND THEN RETURN false; END IF;
 INSERT INTO public.build_events(build_id,kind,worker,checkpoint_path,source_build_id,checkpoint_round,checkpoint_parts,checkpoint_bytes)
 VALUES(_build,'checkpoint_recovered',_worker,_path,_source,_round,_parts,_bytes);
 RETURN true;
END $$;
REVOKE ALL ON FUNCTION public.record_checkpoint_recovery(uuid,text,text,uuid,integer,integer,bigint) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.record_checkpoint_recovery(uuid,text,text,uuid,integer,integer,bigint) TO service_role;
REVOKE ALL ON FUNCTION public.record_build_transition(),public.sync_game_address() FROM PUBLIC,anon,authenticated;