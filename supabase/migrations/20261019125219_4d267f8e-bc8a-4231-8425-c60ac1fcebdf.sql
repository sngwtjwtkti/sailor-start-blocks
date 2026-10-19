CREATE OR REPLACE FUNCTION public.guard_build_start() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
  IF NEW.status IN ('queued','running') THEN
    PERFORM pg_advisory_xact_lock(hashtextextended(NEW.game_id::text,0));
    IF EXISTS(SELECT 1 FROM public.builds WHERE game_id=NEW.game_id AND status IN ('queued','running')) THEN
      RAISE EXCEPTION 'A build is already active for this game. Continue the existing build.';
    END IF;
    IF NEW.checkpoint_path IS NULL THEN
      SELECT checkpoint_path INTO NEW.checkpoint_path FROM public.builds
        WHERE game_id=NEW.game_id AND owner_id=NEW.owner_id AND status IN ('failed','paused')
          AND request IS NOT DISTINCT FROM NEW.request AND checkpoint_path IS NOT NULL
        ORDER BY created_at DESC LIMIT 1;
    END IF;
  END IF;
  RETURN NEW;
END $$;
REVOKE ALL ON FUNCTION public.guard_build_start() FROM PUBLIC,anon,authenticated;
CREATE TRIGGER builds_guard_start BEFORE INSERT ON public.builds FOR EACH ROW EXECUTE FUNCTION public.guard_build_start();
CREATE OR REPLACE FUNCTION public.sync_build_message() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
 IF NEW.status='paused' THEN UPDATE public.messages SET state='paused',pending=false,content='Your build is saved. Tap Continue to pick up where I stopped.' WHERE id=NEW.message_id;
 ELSIF NEW.status='failed' THEN UPDATE public.messages SET state='failed',pending=false,content=coalesce(NEW.error,'The build needs a retry.') WHERE id=NEW.message_id;
 ELSIF NEW.status='passed' THEN UPDATE public.messages SET state='done',pending=false WHERE id=NEW.message_id;
 ELSIF NEW.status='queued' AND OLD.status IN ('paused','failed') THEN UPDATE public.messages SET state='running',pending=true,content='Your saved build is queued to continue.' WHERE id=NEW.message_id;
 END IF; RETURN NEW;
END $$;
REVOKE ALL ON FUNCTION public.sync_build_message() FROM PUBLIC,anon,authenticated;