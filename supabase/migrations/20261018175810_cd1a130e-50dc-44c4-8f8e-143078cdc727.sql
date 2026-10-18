ALTER TABLE public.games
  ADD COLUMN IF NOT EXISTS slug text UNIQUE,
  ADD COLUMN IF NOT EXISTS custom_domain text UNIQUE,
  ADD COLUMN IF NOT EXISTS domain_status text NOT NULL DEFAULT 'none',
  ADD COLUMN IF NOT EXISTS cf_hostname_id text;

CREATE OR REPLACE FUNCTION public.validate_game_hosting()
RETURNS trigger LANGUAGE plpgsql SET search_path = public AS $$
BEGIN
  IF NEW.slug IS NOT NULL THEN
    NEW.slug := lower(NEW.slug);
    IF NEW.slug !~ '^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$' OR NEW.slug IN ('www','api','app','play','g','admin','domains','mail') THEN
      RAISE EXCEPTION 'Invalid name: use 3-40 letters, numbers or dashes';
    END IF;
  END IF;
  IF NEW.custom_domain IS NOT NULL THEN
    NEW.custom_domain := lower(NEW.custom_domain);
    IF NEW.custom_domain !~ '^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$' THEN
      RAISE EXCEPTION 'Invalid domain';
    END IF;
  END IF;
  -- status / cf id are only changed by the server
  IF current_user = 'authenticated' THEN
    IF NEW.custom_domain IS DISTINCT FROM OLD.custom_domain THEN
      NEW.domain_status := 'none'; NEW.cf_hostname_id := NULL;
    ELSE
      NEW.domain_status := OLD.domain_status; NEW.cf_hostname_id := OLD.cf_hostname_id;
    END IF;
  END IF;
  RETURN NEW;
END $$;

DROP TRIGGER IF EXISTS games_validate_hosting ON public.games;
CREATE TRIGGER games_validate_hosting BEFORE INSERT OR UPDATE ON public.games
FOR EACH ROW EXECUTE FUNCTION public.validate_game_hosting();

CREATE OR REPLACE FUNCTION public.public_game_by_host(_slug text, _domain text)
RETURNS TABLE(id uuid, title text, bundle_path text, watermark boolean)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT g.id, g.title, v.bundle_path,
         NOT (g.custom_domain IS NOT NULL AND g.custom_domain = lower(_domain) AND coalesce(p.plan,'free') <> 'free')
  FROM public.games g
  JOIN public.game_versions v ON v.game_id = g.id AND v.version = g.version
  LEFT JOIN public.profiles p ON p.id = g.owner_id
  WHERE g.is_public AND v.bundle_path IS NOT NULL
    AND ((_slug IS NOT NULL AND g.slug = lower(_slug))
      OR (_domain IS NOT NULL AND g.custom_domain = lower(_domain) AND g.domain_status = 'active'))
  LIMIT 1
$$;
REVOKE ALL ON FUNCTION public.public_game_by_host(text, text) FROM public, anon, authenticated;
GRANT EXECUTE ON FUNCTION public.public_game_by_host(text, text) TO service_role;