CREATE TABLE public.android_apps (
  game_id uuid PRIMARY KEY REFERENCES public.games(id) ON DELETE CASCADE,
  owner_id uuid NOT NULL,
  package_name text NOT NULL UNIQUE CHECK (package_name ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*){2,}$' AND length(package_name) <= 100),
  app_name text NOT NULL CHECK (length(app_name) BETWEEN 1 AND 50),
  start_url text,
  version_code integer NOT NULL DEFAULT 0,
  version_name text NOT NULL DEFAULT '1.0.0',
  game_version integer,
  status text NOT NULL DEFAULT 'queued' CHECK (status IN ('queued','building','ready','failed')),
  upload_sha256 text,
  play_sha256 text CHECK (play_sha256 IS NULL OR play_sha256 ~ '^([0-9A-F]{2}:){31}[0-9A-F]{2}$'),
  aab_path text,
  error text,
  worker text,
  requested_at timestamptz NOT NULL DEFAULT now(),
  started_at timestamptz,
  finished_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);
GRANT SELECT ON public.android_apps TO authenticated;
GRANT ALL ON public.android_apps TO service_role;
ALTER TABLE public.android_apps ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Owners see their Android app" ON public.android_apps FOR SELECT TO authenticated USING (owner_id = auth.uid());
CREATE INDEX android_apps_queue ON public.android_apps (requested_at) WHERE status = 'queued';

CREATE OR REPLACE FUNCTION public.android_apps_touch() RETURNS trigger LANGUAGE plpgsql SET search_path = public AS $$
BEGIN NEW.updated_at = now(); RETURN NEW; END $$;
CREATE TRIGGER android_apps_touch BEFORE UPDATE ON public.android_apps FOR EACH ROW EXECUTE FUNCTION public.android_apps_touch();

-- Owner asks for a new signed bundle. Every request gets a higher versionCode, as Google Play requires.
CREATE OR REPLACE FUNCTION public.request_android_build(_game uuid, _app_name text DEFAULT NULL)
RETURNS public.android_apps LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
DECLARE g public.games; pl text; row public.android_apps; base text; pkg text; n int := 0;
BEGIN
  SELECT * INTO g FROM public.games WHERE id = _game AND owner_id = auth.uid();
  IF NOT FOUND THEN RAISE EXCEPTION 'GAME_NOT_FOUND'; END IF;
  SELECT coalesce(plan,'free') INTO pl FROM public.profiles WHERE id = auth.uid();
  IF coalesce(pl,'free') = 'free' AND NOT public.is_unlimited(auth.uid()) THEN RAISE EXCEPTION 'PLAN_REQUIRED'; END IF;
  IF g.version IS NULL THEN RAISE EXCEPTION 'NOT_BUILT'; END IF;
  IF g.slug IS NULL THEN RAISE EXCEPTION 'NO_ADDRESS'; END IF;
  SELECT * INTO row FROM public.android_apps WHERE game_id = _game FOR UPDATE;
  IF FOUND THEN
    IF row.status IN ('queued','building') THEN RETURN row; END IF;
    UPDATE public.android_apps SET status='queued', version_code=row.version_code+1,
      version_name='1.0.'||(row.version_code+1), game_version=g.version,
      app_name=coalesce(nullif(left(btrim(_app_name),50),''),row.app_name),
      start_url='https://'||g.slug||'.sailor.games/', error=NULL, requested_at=now(), started_at=NULL, finished_at=NULL, worker=NULL
      WHERE game_id=_game RETURNING * INTO row;
    RETURN row;
  END IF;
  base := 'games.sailor.' || regexp_replace(replace(g.slug,'-','_'), '^([0-9])', 'g\1');
  pkg := base;
  WHILE EXISTS (SELECT 1 FROM public.android_apps WHERE package_name = pkg) LOOP n := n + 1; pkg := base || n; END LOOP;
  INSERT INTO public.android_apps (game_id, owner_id, package_name, app_name, start_url, version_code, version_name, game_version)
  VALUES (_game, auth.uid(), pkg, coalesce(nullif(left(btrim(coalesce(_app_name, g.title)),50),''),'Sailor game'),
          'https://'||g.slug||'.sailor.games/', 1, '1.0.1', g.version)
  RETURNING * INTO row;
  RETURN row;
END $$;
REVOKE ALL ON FUNCTION public.request_android_build(uuid,text) FROM PUBLIC, anon;
GRANT EXECUTE ON FUNCTION public.request_android_build(uuid,text) TO authenticated;

CREATE OR REPLACE FUNCTION public.set_android_play_fingerprint(_game uuid, _sha text)
RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
DECLARE s text := nullif(upper(btrim(coalesce(_sha,''))),'');
BEGIN
  IF s IS NOT NULL AND s !~ '^([0-9A-F]{2}:){31}[0-9A-F]{2}$' THEN RAISE EXCEPTION 'BAD_FINGERPRINT'; END IF;
  UPDATE public.android_apps SET play_sha256 = s WHERE game_id = _game AND owner_id = auth.uid();
  IF NOT FOUND THEN RAISE EXCEPTION 'GAME_NOT_FOUND'; END IF;
END $$;
REVOKE ALL ON FUNCTION public.set_android_play_fingerprint(uuid,text) FROM PUBLIC, anon;
GRANT EXECUTE ON FUNCTION public.set_android_play_fingerprint(uuid,text) TO authenticated;

-- Approved engine workers only; one job per call, never two workers on the same app.
CREATE OR REPLACE FUNCTION public.claim_android_build(_worker text, _release text)
RETURNS SETOF public.android_apps LANGUAGE plpgsql SECURITY DEFINER SET search_path = public AS $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM public.engine_release_policy p JOIN public.engine_workers w ON w.release = p.expected_release
     WHERE p.id AND w.worker = _worker AND w.release = _release AND w.updated_at > now() - interval '1 minute') THEN
    RAISE EXCEPTION 'ENGINE_DEPLOYMENT_BLOCKED'; END IF;
  -- A worker that vanished mid-package leaves a stale job; packaging is free, so simply retry it.
  UPDATE public.android_apps SET status='queued', worker=NULL WHERE status='building' AND started_at < now() - interval '20 minutes';
  RETURN QUERY UPDATE public.android_apps SET status='building', started_at=now(), worker=_worker
    WHERE game_id = (SELECT game_id FROM public.android_apps WHERE status='queued' ORDER BY requested_at LIMIT 1 FOR UPDATE SKIP LOCKED)
    RETURNING *;
END $$;
REVOKE ALL ON FUNCTION public.claim_android_build(text,text) FROM PUBLIC, anon, authenticated;
GRANT EXECUTE ON FUNCTION public.claim_android_build(text,text) TO service_role;

-- Digital Asset Links for a game address: only ready apps of public games.
CREATE OR REPLACE FUNCTION public.android_assetlinks(_slug text, _domain text)
RETURNS TABLE(package_name text, fingerprints text[]) LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT a.package_name, array_remove(ARRAY[a.upload_sha256, a.play_sha256], NULL)
  FROM public.android_apps a JOIN public.games g ON g.id = a.game_id
  WHERE g.is_public AND a.upload_sha256 IS NOT NULL
    AND ((_slug IS NOT NULL AND g.slug = lower(_slug)) OR (_domain IS NOT NULL AND g.custom_domain = lower(_domain) AND g.domain_status = 'active'))
  LIMIT 1
$$;
REVOKE ALL ON FUNCTION public.android_assetlinks(text,text) FROM PUBLIC, anon, authenticated;
GRANT EXECUTE ON FUNCTION public.android_assetlinks(text,text) TO service_role;

CREATE POLICY "Owners download their Android bundles" ON storage.objects FOR SELECT TO authenticated
USING (bucket_id = 'android-builds' AND EXISTS (SELECT 1 FROM public.android_apps a WHERE a.owner_id = auth.uid() AND a.game_id::text = (storage.foldername(name))[1]));