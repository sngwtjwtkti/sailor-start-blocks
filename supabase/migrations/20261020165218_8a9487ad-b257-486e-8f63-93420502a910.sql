CREATE FUNCTION public.guard_creator_uploads() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ BEGIN
 PERFORM pg_advisory_xact_lock(hashtextextended('creator-upload:'||NEW.owner_id::text,0));
 IF (SELECT count(*) FROM public.creator_images WHERE owner_id=NEW.owner_id AND created_at>now()-interval '1 minute')>=20 OR (SELECT count(*) FROM public.creator_images WHERE owner_id=NEW.owner_id AND created_at>now()-interval '1 day')>=200 THEN RAISE EXCEPTION 'UPLOAD_RATE_LIMIT'; END IF;
 IF (SELECT coalesce(sum(bytes),0) FROM public.creator_images WHERE owner_id=NEW.owner_id)+NEW.bytes>524288000 THEN RAISE EXCEPTION 'UPLOAD_STORAGE_LIMIT'; END IF;
 RETURN NEW; END $$;
REVOKE ALL ON FUNCTION public.guard_creator_uploads() FROM PUBLIC,anon,authenticated;
CREATE TRIGGER creator_images_guard_uploads BEFORE INSERT ON public.creator_images FOR EACH ROW EXECUTE FUNCTION public.guard_creator_uploads();
CREATE INDEX creator_images_owner_time ON public.creator_images(owner_id,created_at);
CREATE OR REPLACE FUNCTION public.guard_build_start() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ BEGIN
 IF NEW.status IN ('queued','running') THEN
  PERFORM pg_advisory_xact_lock(hashtextextended(NEW.game_id::text,0));
  IF EXISTS(SELECT 1 FROM public.builds WHERE game_id=NEW.game_id AND status IN ('queued','running')) THEN RAISE EXCEPTION 'A build is already active for this game. Continue the existing build.'; END IF;
  IF NEW.checkpoint_path IS NULL THEN
   SELECT checkpoint_path INTO NEW.checkpoint_path FROM public.builds WHERE game_id=NEW.game_id AND owner_id=NEW.owner_id AND status IN ('failed','paused') AND request IS NOT DISTINCT FROM NEW.request AND image_ids=NEW.image_ids AND checkpoint_path IS NOT NULL ORDER BY created_at DESC LIMIT 1;
  END IF;
 END IF; RETURN NEW; END $$;
ALTER TRIGGER builds_bind_images ON public.builds RENAME TO builds_aa_bind_images;
CREATE OR REPLACE FUNCTION public.assign_game_slug() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ DECLARE candidate text; BEGIN
 NEW.slug:=nullif(lower(trim(NEW.slug)),'');
 IF NEW.slug IS NULL THEN LOOP
  candidate:=substr(replace(gen_random_uuid()::text,'-',''),1,6);
  PERFORM pg_advisory_xact_lock(hashtextextended('game-address:'||candidate,0));
  IF NOT EXISTS(SELECT 1 FROM public.games WHERE slug=candidate AND id<>NEW.id) AND NOT EXISTS(SELECT 1 FROM public.android_apps WHERE game_id<>NEW.id AND start_url='https://'||candidate||'.sailor.games/') THEN NEW.slug:=candidate; EXIT; END IF;
 END LOOP;
 ELSE PERFORM pg_advisory_xact_lock(hashtextextended('game-address:'||NEW.slug,0)); END IF;
 RETURN NEW; END $$;
CREATE OR REPLACE FUNCTION public.sync_game_address() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ BEGIN
 IF TG_OP='DELETE' THEN DELETE FROM public.game_addresses WHERE slug=OLD.slug; RETURN OLD; END IF;
 IF TG_OP='UPDATE' AND OLD.slug IS DISTINCT FROM NEW.slug AND NOT EXISTS(SELECT 1 FROM public.android_apps WHERE game_id=NEW.id AND start_url='https://'||OLD.slug||'.sailor.games/') THEN DELETE FROM public.game_addresses WHERE slug=OLD.slug; END IF;
 IF TG_OP='INSERT' OR OLD.slug IS DISTINCT FROM NEW.slug THEN INSERT INTO public.game_addresses(slug) VALUES(NEW.slug) ON CONFLICT DO NOTHING; END IF;
 RETURN NEW; END $$;