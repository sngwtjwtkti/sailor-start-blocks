ALTER TABLE public.builds ADD COLUMN IF NOT EXISTS stop_requested boolean NOT NULL DEFAULT false;
CREATE OR REPLACE FUNCTION public.stop_build(_build uuid) RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
DECLARE n int;
BEGIN
  UPDATE public.builds b SET stop_requested = true
  WHERE b.id = _build AND b.status IN ('queued','running')
    AND EXISTS (SELECT 1 FROM public.games g WHERE g.id = b.game_id AND g.owner_id = auth.uid());
  GET DIAGNOSTICS n = ROW_COUNT;
  RETURN jsonb_build_object('ok', n > 0);
END $$;
REVOKE ALL ON FUNCTION public.stop_build(uuid) FROM public, anon;
GRANT EXECUTE ON FUNCTION public.stop_build(uuid) TO authenticated;
CREATE OR REPLACE FUNCTION public.clear_stop_on_resume() RETURNS trigger LANGUAGE plpgsql SET search_path = public AS $$
BEGIN IF NEW.status = 'queued' AND OLD.status IS DISTINCT FROM 'queued' THEN NEW.stop_requested := false; END IF; RETURN NEW; END $$;
DROP TRIGGER IF EXISTS builds_clear_stop ON public.builds;
CREATE TRIGGER builds_clear_stop BEFORE UPDATE ON public.builds FOR EACH ROW EXECUTE FUNCTION public.clear_stop_on_resume();