ALTER TABLE public.builds ADD COLUMN source_message_id uuid REFERENCES public.messages(id) ON DELETE SET NULL;
CREATE INDEX builds_source_message ON public.builds(source_message_id);
CREATE OR REPLACE FUNCTION public.bind_build_images() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ DECLARE m public.messages; BEGIN
 IF NEW.source_message_id IS NOT NULL THEN
  SELECT * INTO m FROM public.messages WHERE id=NEW.source_message_id AND game_id=NEW.game_id AND owner_id=NEW.owner_id AND role='user';
  IF NOT FOUND THEN RAISE EXCEPTION 'SOURCE_MESSAGE_NOT_FOUND'; END IF;
  IF NEW.request IS NOT NULL AND NEW.request IS DISTINCT FROM m.content THEN RAISE EXCEPTION 'SOURCE_REQUEST_MISMATCH'; END IF;
  NEW.image_ids:=m.image_ids;
 ELSE
  SELECT * INTO m FROM public.messages WHERE game_id=NEW.game_id AND owner_id=NEW.owner_id AND role='user' AND (NEW.request IS NULL OR content=NEW.request) ORDER BY seq DESC LIMIT 1;
  IF cardinality(m.image_ids)>0 THEN RAISE EXCEPTION 'SOURCE_MESSAGE_REQUIRED: reopen Sailor to send images safely'; END IF;
  NEW.image_ids:='{}'::uuid[];
 END IF; RETURN NEW; END $$;
CREATE FUNCTION public.request_creator_build(_owner uuid,_source uuid,_daily_limit integer DEFAULT 30) RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ DECLARE m public.messages; g public.games; b public.builds; reply uuid; edit_request text; BEGIN
 SELECT * INTO m FROM public.messages WHERE id=_source AND owner_id=_owner AND role='user';
 IF NOT FOUND THEN RAISE EXCEPTION 'SOURCE_MESSAGE_NOT_FOUND'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended('creator-build:'||_owner::text,0));
 SELECT * INTO g FROM public.games WHERE id=m.game_id AND owner_id=_owner FOR UPDATE;
 IF NOT FOUND THEN RAISE EXCEPTION 'GAME_NOT_FOUND'; END IF;
 SELECT * INTO b FROM public.builds WHERE source_message_id=_source ORDER BY created_at DESC LIMIT 1;
 IF FOUND THEN RETURN jsonb_build_object('build_id',b.id,'status',b.status,'existing',true); END IF;
 IF EXISTS(SELECT 1 FROM public.builds WHERE game_id=g.id AND status IN ('queued','running')) THEN RAISE EXCEPTION 'A build is already active for this game'; END IF;
 IF NOT public.is_unlimited(_owner) AND (SELECT count(*) FROM public.builds WHERE owner_id=_owner AND created_at>=date_trunc('day',now()))>=greatest(1,least(coalesce(_daily_limit,30),10000)) THEN RAISE EXCEPTION 'DAILY_BUILD_LIMIT'; END IF;
 IF coalesce(g.version,0)>0 THEN edit_request:=m.content; END IF;
 INSERT INTO public.messages(game_id,owner_id,role,kind,content,state,pending) VALUES(g.id,_owner,'sailor','build','Reading your request','running',true) RETURNING id INTO reply;
 INSERT INTO public.builds(game_id,owner_id,request,message_id,source_message_id) VALUES(g.id,_owner,edit_request,reply,_source) RETURNING * INTO b;
 UPDATE public.games SET status='building' WHERE id=g.id;
 RETURN jsonb_build_object('build_id',b.id,'status',b.status,'existing',false);
END $$;
REVOKE ALL ON FUNCTION public.request_creator_build(uuid,uuid,integer) FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.request_creator_build(uuid,uuid,integer) TO service_role;