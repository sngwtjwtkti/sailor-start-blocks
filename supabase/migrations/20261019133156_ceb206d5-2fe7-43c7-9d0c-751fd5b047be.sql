CREATE OR REPLACE FUNCTION public.guard_stale_build_message() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
BEGIN
  IF NEW.kind='build' AND NEW.state='running' AND EXISTS(
    SELECT 1 FROM public.builds b WHERE b.message_id=NEW.id
      AND b.status IN ('paused','failed','passed')
      AND b.created_at=(SELECT max(created_at) FROM public.builds WHERE message_id=NEW.id)
  ) THEN
    NEW.state:=OLD.state; NEW.content:=OLD.content; NEW.pending:=OLD.pending; NEW.progress:=OLD.progress;
  END IF;
  RETURN NEW;
END $$;
REVOKE ALL ON FUNCTION public.guard_stale_build_message() FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.guard_stale_build_message() TO service_role;
DROP TRIGGER IF EXISTS messages_guard_stale_build ON public.messages;
CREATE TRIGGER messages_guard_stale_build BEFORE UPDATE ON public.messages FOR EACH ROW EXECUTE FUNCTION public.guard_stale_build_message();
UPDATE public.messages SET state='paused', pending=false,
  content='Stopped. Everything Sailor made so far is saved. Tap Continue to carry on from exactly here.'
  WHERE id='8aa77f7c-8a35-4fd2-8bf9-9b9088f128b6';