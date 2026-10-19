ALTER TABLE public.builds ADD COLUMN IF NOT EXISTS heartbeat_at timestamptz;
CREATE INDEX IF NOT EXISTS builds_running_heartbeat_idx ON public.builds (heartbeat_at) WHERE status='running';
CREATE OR REPLACE FUNCTION public.resume_build(_build uuid)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE b public.builds; avail numeric;
BEGIN
  SELECT * INTO b FROM public.builds WHERE id=_build AND owner_id=auth.uid() FOR UPDATE;
  IF b.id IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  PERFORM pg_advisory_xact_lock(hashtextextended(b.game_id::text,0));
  IF b.status NOT IN ('paused','failed') THEN RETURN jsonb_build_object('ok',false,'reason','not resumable'); END IF;
  IF EXISTS(SELECT 1 FROM public.builds WHERE game_id=b.game_id AND id<>b.id AND status IN ('queued','running')) THEN
    RETURN jsonb_build_object('ok',false,'reason','already building');
  END IF;
  PERFORM public.ensure_wallet(b.owner_id);
  SELECT balance-held INTO avail FROM public.wallets WHERE user_id=b.owner_id;
  IF NOT public.is_unlimited(b.owner_id) AND coalesce(avail,0)<=0 THEN RETURN jsonb_build_object('ok',false,'reason','OUT_OF_CREDITS'); END IF;
  UPDATE public.builds SET status='queued',started_at=NULL,heartbeat_at=NULL,finished_at=NULL,paused_at=NULL,error=NULL,stop_requested=false WHERE id=_build;
  UPDATE public.messages SET state='running',pending=true,content='Continuing your saved build' WHERE id=b.message_id;
  UPDATE public.games SET status='building' WHERE id=b.game_id AND status<>'ready';
  RETURN jsonb_build_object('ok',true,'build_id',b.id);
END $$;
REVOKE ALL ON FUNCTION public.resume_build(uuid) FROM PUBLIC,anon;
GRANT EXECUTE ON FUNCTION public.resume_build(uuid) TO authenticated,service_role;