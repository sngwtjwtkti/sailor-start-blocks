ALTER TABLE public.profiles ADD COLUMN appearance text NOT NULL DEFAULT 'dark' CHECK (appearance IN ('dark','light','system')), ADD COLUMN currency text NOT NULL DEFAULT 'auto' CHECK (currency='auto' OR currency ~ '^[A-Z]{3}$');
GRANT UPDATE(display_name,appearance,currency) ON public.profiles TO authenticated;
CREATE TABLE public.creator_images(id uuid PRIMARY KEY DEFAULT gen_random_uuid(),owner_id uuid NOT NULL REFERENCES public.profiles(id),path text NOT NULL UNIQUE,mime text NOT NULL CHECK(mime IN ('image/png','image/jpeg','image/webp')),bytes integer NOT NULL CHECK(bytes BETWEEN 1 AND 5242880),name text NOT NULL CHECK(length(name) BETWEEN 1 AND 120),created_at timestamptz NOT NULL DEFAULT now(),updated_at timestamptz NOT NULL DEFAULT now());
GRANT SELECT ON public.creator_images TO authenticated; GRANT ALL ON public.creator_images TO service_role;
ALTER TABLE public.creator_images ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Creator reads own images or owner reviews reports" ON public.creator_images FOR SELECT TO authenticated USING(owner_id=auth.uid() OR public.is_sailor_owner());
CREATE TRIGGER creator_images_updated BEFORE UPDATE ON public.creator_images FOR EACH ROW EXECUTE FUNCTION public.set_updated_at();
CREATE TABLE public.bug_reports(id uuid PRIMARY KEY DEFAULT gen_random_uuid(),owner_id uuid NOT NULL REFERENCES public.profiles(id),description text NOT NULL CHECK(length(trim(description)) BETWEEN 1 AND 10000),image_ids uuid[] NOT NULL DEFAULT '{}',page text NOT NULL DEFAULT '',status text NOT NULL DEFAULT 'new' CHECK(status IN ('new','reviewing','resolved')),created_at timestamptz NOT NULL DEFAULT now(),updated_at timestamptz NOT NULL DEFAULT now());
GRANT SELECT ON public.bug_reports TO authenticated; GRANT ALL ON public.bug_reports TO service_role;
ALTER TABLE public.bug_reports ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Creator and owner read bug reports" ON public.bug_reports FOR SELECT TO authenticated USING(owner_id=auth.uid() OR public.is_sailor_owner());
CREATE TRIGGER bug_reports_updated BEFORE UPDATE ON public.bug_reports FOR EACH ROW EXECUTE FUNCTION public.set_updated_at();
ALTER TABLE public.messages ADD COLUMN image_ids uuid[] NOT NULL DEFAULT '{}';
GRANT INSERT(image_ids) ON public.messages TO authenticated;
CREATE FUNCTION public.validate_message_images() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ BEGIN
 IF cardinality(NEW.image_ids)>4 THEN RAISE EXCEPTION 'Choose up to four images'; END IF;
 IF EXISTS(SELECT 1 FROM unnest(NEW.image_ids) i WHERE NOT EXISTS(SELECT 1 FROM public.creator_images c WHERE c.id=i AND c.owner_id=NEW.owner_id)) THEN RAISE EXCEPTION 'Image not in your account'; END IF;
 RETURN NEW; END $$;
CREATE TRIGGER messages_validate_images BEFORE INSERT ON public.messages FOR EACH ROW EXECUTE FUNCTION public.validate_message_images();
CREATE POLICY "Creator reads private uploads" ON storage.objects FOR SELECT TO authenticated USING(bucket_id='creator-uploads' AND ((storage.foldername(name))[1]=auth.uid()::text OR public.is_sailor_owner()));
CREATE OR REPLACE FUNCTION public.game_slug_available(_slug text,_game uuid) RETURNS boolean LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path=public AS $$ DECLARE s text:=lower(trim(_slug)); own_slug text; BEGIN
 SELECT slug INTO own_slug FROM public.games WHERE id=_game AND owner_id=auth.uid();
 IF NOT FOUND OR auth.uid() IS NULL THEN RAISE EXCEPTION 'Not your game'; END IF;
 IF s IS NULL OR s !~ '^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$' OR s IN ('www','api','app','play','g','admin','domains','mail') OR s ~ '^a[0-9a-f]{32}$' THEN RETURN false; END IF;
 RETURN (s=own_slug OR NOT EXISTS(SELECT 1 FROM public.games WHERE slug=s)) AND NOT EXISTS(SELECT 1 FROM public.android_apps WHERE game_id<>_game AND start_url='https://'||s||'.sailor.games/'); END $$;
REVOKE ALL ON FUNCTION public.game_slug_available(text,uuid) FROM PUBLIC,anon; GRANT EXECUTE ON FUNCTION public.game_slug_available(text,uuid) TO authenticated,service_role;
CREATE FUNCTION public.rename_game_address(_game uuid,_slug text) RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ DECLARE s text:=lower(trim(_slug)); g public.games; BEGIN
 SELECT * INTO g FROM public.games WHERE id=_game AND owner_id=auth.uid() FOR UPDATE;
 IF NOT FOUND OR auth.uid() IS NULL THEN RAISE EXCEPTION 'Not your game'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended('game-address:'||s,0));
 IF NOT public.game_slug_available(s,_game) THEN RAISE EXCEPTION 'That name is unavailable'; END IF;
 UPDATE public.games SET slug=s WHERE id=_game RETURNING * INTO g;
 RETURN jsonb_build_object('id',g.id,'slug',g.slug,'custom_domain',g.custom_domain,'domain_status',g.domain_status); END $$;
REVOKE ALL ON FUNCTION public.rename_game_address(uuid,text) FROM PUBLIC,anon; GRANT EXECUTE ON FUNCTION public.rename_game_address(uuid,text) TO authenticated;
CREATE FUNCTION public.guard_android_address() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ BEGIN
 IF NEW.slug ~ '^a[0-9a-f]{32}$' OR EXISTS(SELECT 1 FROM public.android_apps WHERE game_id<>NEW.id AND start_url='https://'||NEW.slug||'.sailor.games/') THEN RAISE EXCEPTION 'This address is reserved for an installed Android app'; END IF;
 RETURN NEW; END $$;
CREATE TRIGGER games_guard_android_address BEFORE INSERT OR UPDATE OF slug ON public.games FOR EACH ROW EXECUTE FUNCTION public.guard_android_address();
CREATE OR REPLACE FUNCTION public.public_game_by_host(_slug text,_domain text) RETURNS TABLE(id uuid,title text,bundle_path text,watermark boolean) LANGUAGE sql STABLE SECURITY DEFINER SET search_path=public AS $$
 SELECT g.id,g.title,v.bundle_path,NOT (g.custom_domain IS NOT NULL AND g.custom_domain=lower(_domain) AND coalesce(p.plan,'free')<>'free')
 FROM public.games g JOIN public.game_versions v ON v.game_id=g.id AND v.version=g.version LEFT JOIN public.profiles p ON p.id=g.owner_id
 WHERE g.is_public AND v.bundle_path IS NOT NULL AND ((_slug IS NOT NULL AND (g.slug=lower(_slug) OR EXISTS(SELECT 1 FROM public.android_apps a WHERE a.game_id=g.id AND a.start_url='https://'||lower(_slug)||'.sailor.games/'))) OR (_domain IS NOT NULL AND g.custom_domain=lower(_domain) AND g.domain_status='active')) LIMIT 1 $$;
CREATE OR REPLACE FUNCTION public.android_assetlinks(_slug text,_domain text) RETURNS TABLE(package_name text,fingerprints text[]) LANGUAGE sql STABLE SECURITY DEFINER SET search_path=public AS $$
 SELECT a.package_name,array_remove(ARRAY[a.upload_sha256,a.play_sha256],NULL) FROM public.android_apps a JOIN public.games g ON g.id=a.game_id
 WHERE g.is_public AND a.upload_sha256 IS NOT NULL AND ((_slug IS NOT NULL AND (g.slug=lower(_slug) OR a.start_url='https://'||lower(_slug)||'.sailor.games/')) OR (_domain IS NOT NULL AND g.custom_domain=lower(_domain) AND g.domain_status='active')) LIMIT 1 $$;
CREATE OR REPLACE FUNCTION public.request_android_build(_game uuid,_app_name text DEFAULT NULL) RETURNS public.android_apps LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$
DECLARE g public.games; pl text; row public.android_apps; pkg text; BEGIN
 SELECT * INTO g FROM public.games WHERE id=_game AND owner_id=auth.uid() FOR UPDATE;
 IF NOT FOUND THEN RAISE EXCEPTION 'GAME_NOT_FOUND'; END IF;
 SELECT coalesce(plan,'free') INTO pl FROM public.profiles WHERE id=auth.uid();
 IF coalesce(pl,'free')='free' AND NOT public.is_unlimited(auth.uid()) THEN RAISE EXCEPTION 'PLAN_REQUIRED'; END IF;
 IF g.version IS NULL OR g.version<1 OR NOT EXISTS(SELECT 1 FROM public.game_versions WHERE game_id=g.id AND version=g.version AND bundle_path IS NOT NULL) THEN RAISE EXCEPTION 'NOT_BUILT'; END IF;
 IF NOT g.is_public THEN RAISE EXCEPTION 'Publish the game first'; END IF;
 SELECT * INTO row FROM public.android_apps WHERE game_id=_game FOR UPDATE;
 IF FOUND THEN
  IF row.status IN ('queued','building') THEN RETURN row; END IF;
  UPDATE public.android_apps SET status='queued',version_code=row.version_code+1,version_name='1.0.'||(row.version_code+1),game_version=g.version,app_name=coalesce(nullif(left(btrim(_app_name),50),''),row.app_name),error=NULL,requested_at=now(),started_at=NULL,finished_at=NULL,worker=NULL WHERE game_id=_game RETURNING * INTO row;
  RETURN row;
 END IF;
 pkg:='games.sailor.g'||replace(_game::text,'-','');
 INSERT INTO public.android_apps(game_id,owner_id,package_name,app_name,start_url,version_code,version_name,game_version) VALUES(_game,auth.uid(),pkg,coalesce(nullif(left(btrim(coalesce(_app_name,g.title)),50),''),'Sailor game'),'https://a'||replace(_game::text,'-','')||'.sailor.games/',1,'1.0.1',g.version) RETURNING * INTO row;
 RETURN row;
END $$;