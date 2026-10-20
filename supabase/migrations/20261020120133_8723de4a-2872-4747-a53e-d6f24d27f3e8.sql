CREATE OR REPLACE FUNCTION public.stop_build(_build uuid) RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
DECLARE b public.builds;
BEGIN
  UPDATE public.builds x SET stop_requested = true, status = 'paused', paused_at = now(), heartbeat_at = NULL,
    error = 'STOPPED: stopped by owner'
  WHERE x.id = _build AND x.status IN ('queued','running')
    AND EXISTS (SELECT 1 FROM public.games g WHERE g.id = x.game_id AND g.owner_id = auth.uid())
  RETURNING * INTO b;
  IF b.id IS NULL THEN RETURN jsonb_build_object('ok', false); END IF;
  UPDATE public.messages SET state='paused', pending=false, content='Stopped. Everything Sailor made so far is saved. Tap Continue to carry on from exactly here.' WHERE id=b.message_id;
  UPDATE public.games g SET status = CASE WHEN EXISTS (SELECT 1 FROM public.game_versions v WHERE v.game_id=g.id) THEN 'ready'::game_status ELSE g.status END WHERE g.id=b.game_id;
  RETURN jsonb_build_object('ok', true);
END $$;
REVOKE ALL ON FUNCTION public.stop_build(uuid) FROM public, anon;
GRANT EXECUTE ON FUNCTION public.stop_build(uuid) TO authenticated;

-- Unstick the stopped Spider-Man build that was left queued.
UPDATE public.builds SET status='paused', paused_at=now(), error='STOPPED: stopped by owner' WHERE id='8c0ac9b2-bc16-453c-959d-97a6b6b6d913' AND status='queued';
UPDATE public.messages SET state='paused', pending=false, content='Stopped. Everything Sailor made so far is saved. Tap Continue to carry on from exactly here.' WHERE id='18295182-b848-4d97-9655-cf84af00ab00';
UPDATE public.games SET status='ready' WHERE id='7fec79d2-399b-4fdc-bf63-f3b3ea041912';