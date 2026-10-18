ALTER TABLE public.games ADD COLUMN IF NOT EXISTS is_public boolean NOT NULL DEFAULT false;

CREATE OR REPLACE FUNCTION public.public_game_bundle(_game uuid)
RETURNS TABLE(title text, bundle_path text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT g.title, v.bundle_path
  FROM public.games g
  JOIN public.game_versions v ON v.game_id = g.id AND v.version = g.version
  WHERE g.id = _game AND g.is_public AND v.bundle_path IS NOT NULL
$$;
REVOKE ALL ON FUNCTION public.public_game_bundle(uuid) FROM public;
GRANT EXECUTE ON FUNCTION public.public_game_bundle(uuid) TO anon, authenticated, service_role;