CREATE OR REPLACE FUNCTION public.game_slug_available(_slug text, _game uuid) RETURNS boolean LANGUAGE plpgsql STABLE SECURITY INVOKER SET search_path=public AS $$
DECLARE s text:=lower(trim(_slug)); own_slug text;
BEGIN
 SELECT slug INTO own_slug FROM public.games WHERE id=_game AND owner_id=auth.uid();
 IF NOT FOUND OR auth.uid() IS NULL THEN RAISE EXCEPTION 'Not your game'; END IF;
 IF s IS NULL OR s !~ '^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$' OR s IN ('www','api','app','play','g','admin','domains','mail') THEN RETURN false; END IF;
 RETURN s=own_slug OR NOT EXISTS(SELECT 1 FROM public.game_addresses WHERE slug=s);
END $$;
ALTER FUNCTION public.assign_game_slug() SECURITY DEFINER;
REVOKE ALL ON FUNCTION public.assign_game_slug() FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.assign_game_slug() TO service_role;