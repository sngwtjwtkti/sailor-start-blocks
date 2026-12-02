-- Sailor game store: browse feed, categories, search, ratings, play counts, creator pages, remix counts, reports,
-- and a review gate before a newly published game is listed. Existing public games stay listed (review_status defaults to 'approved').
-- Nothing here changes how a game is built, published or played: public_game_bundle and /g/<slug> are untouched.

ALTER TABLE public.games
  ADD COLUMN IF NOT EXISTS category text,
  ADD COLUMN IF NOT EXISTS review_status text NOT NULL DEFAULT 'approved',
  ADD COLUMN IF NOT EXISTS review_flags jsonb NOT NULL DEFAULT '[]'::jsonb,
  ADD COLUMN IF NOT EXISTS reviewed_at timestamptz;
ALTER TABLE public.games DROP CONSTRAINT IF EXISTS games_review_status_check;
ALTER TABLE public.games ADD CONSTRAINT games_review_status_check CHECK (review_status IN ('approved','pending','blocked'));
ALTER TABLE public.games DROP CONSTRAINT IF EXISTS games_category_check;
ALTER TABLE public.games ADD CONSTRAINT games_category_check CHECK (category IS NULL OR category IN ('action','racing','puzzle','platformer','arcade','shooter','sports','casual','strategy','adventure','lab'));

CREATE TABLE IF NOT EXISTS public.game_stats (
  game_id uuid PRIMARY KEY REFERENCES public.games(id) ON DELETE CASCADE,
  plays bigint NOT NULL DEFAULT 0, remixes bigint NOT NULL DEFAULT 0, rating_sum bigint NOT NULL DEFAULT 0, rating_count integer NOT NULL DEFAULT 0,
  last_played_at timestamptz, updated_at timestamptz NOT NULL DEFAULT now());
CREATE TABLE IF NOT EXISTS public.game_ratings (
  game_id uuid NOT NULL REFERENCES public.games(id) ON DELETE CASCADE, user_id uuid NOT NULL REFERENCES auth.users(id) ON DELETE CASCADE,
  stars smallint NOT NULL CHECK (stars BETWEEN 1 AND 5), created_at timestamptz NOT NULL DEFAULT now(), PRIMARY KEY (game_id, user_id));
CREATE TABLE IF NOT EXISTS public.game_reports (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(), game_id uuid NOT NULL REFERENCES public.games(id) ON DELETE CASCADE, reporter_id uuid REFERENCES auth.users(id) ON DELETE SET NULL,
  reason text NOT NULL CHECK (reason IN ('inappropriate','copyright','broken','scam','other')), detail text CHECK (detail IS NULL OR char_length(detail) <= 500),
  status text NOT NULL DEFAULT 'open' CHECK (status IN ('open','dismissed','actioned')), created_at timestamptz NOT NULL DEFAULT now());
CREATE INDEX IF NOT EXISTS game_reports_open ON public.game_reports (game_id) WHERE status = 'open';
CREATE INDEX IF NOT EXISTS games_store_idx ON public.games (created_at DESC) WHERE is_public AND review_status = 'approved';
ALTER TABLE public.game_stats ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.game_ratings ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.game_reports ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON public.game_stats, public.game_ratings, public.game_reports FROM anon, authenticated;

-- Newly published games wait for review before they are listed in the store. They stay playable by link.
CREATE OR REPLACE FUNCTION public.games_review_gate() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
BEGIN
  IF NEW.is_public AND NOT OLD.is_public AND coalesce(auth.role(), 'service_role') <> 'service_role' THEN
    NEW.review_status := 'pending'; NEW.review_flags := '[]'::jsonb; NEW.reviewed_at := NULL;
  END IF;
  RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS games_review_gate ON public.games;
CREATE TRIGGER games_review_gate BEFORE UPDATE OF is_public ON public.games FOR EACH ROW EXECUTE FUNCTION public.games_review_gate();

-- Listing ---------------------------------------------------------------------------------------------------------------
CREATE OR REPLACE FUNCTION public.store_feed(_category text DEFAULT NULL, _q text DEFAULT NULL, _sort text DEFAULT 'new', _creator uuid DEFAULT NULL, _limit integer DEFAULT 24, _offset integer DEFAULT 0)
RETURNS TABLE(id uuid, slug text, title text, category text, thumbnail_path text, creator_id uuid, creator_name text, plays bigint, rating_avg numeric, rating_count integer, created_at timestamptz)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path TO 'public' AS $$
  SELECT g.id, g.slug, g.title, coalesce(g.category, g.genre), g.thumbnail_path, g.owner_id, coalesce(nullif(p.display_name, ''), 'Creator'),
         coalesce(s.plays, 0), CASE WHEN coalesce(s.rating_count, 0) = 0 THEN NULL ELSE round(s.rating_sum::numeric / s.rating_count, 2) END, coalesce(s.rating_count, 0), g.created_at
  FROM public.games g
  LEFT JOIN public.game_stats s ON s.game_id = g.id
  LEFT JOIN public.profiles p ON p.id = g.owner_id
  WHERE g.is_public AND g.review_status = 'approved' AND g.slug IS NOT NULL
    AND (_category IS NULL OR _category = '' OR coalesce(g.category, g.genre) = _category)
    AND (_creator IS NULL OR g.owner_id = _creator)
    AND (_q IS NULL OR btrim(_q) = '' OR g.title ILIKE '%' || replace(replace(replace(btrim(_q), '\', '\\'), '%', '\%'), '_', '\_') || '%')
  ORDER BY
    CASE WHEN _sort = 'popular' THEN coalesce(s.plays, 0) END DESC NULLS LAST,
    CASE WHEN _sort = 'top' THEN (coalesce(s.rating_sum, 0) + 3.5 * 5) / (coalesce(s.rating_count, 0) + 5.0) END DESC NULLS LAST,
    g.created_at DESC
  LIMIT least(greatest(coalesce(_limit, 24), 1), 60) OFFSET greatest(coalesce(_offset, 0), 0)
$$;

CREATE OR REPLACE FUNCTION public.store_categories() RETURNS TABLE(category text, games bigint) LANGUAGE sql STABLE SECURITY DEFINER SET search_path TO 'public' AS $$
  SELECT coalesce(g.category, g.genre, 'casual'), count(*) FROM public.games g WHERE g.is_public AND g.review_status = 'approved' AND g.slug IS NOT NULL GROUP BY 1 ORDER BY 2 DESC, 1
$$;

CREATE OR REPLACE FUNCTION public.store_creator(_creator uuid) RETURNS TABLE(creator_id uuid, creator_name text, games bigint, plays bigint, joined timestamptz)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path TO 'public' AS $$
  SELECT p.id, coalesce(nullif(p.display_name, ''), 'Creator'), count(g.id), coalesce(sum(s.plays), 0)::bigint, p.created_at
  FROM public.profiles p
  JOIN public.games g ON g.owner_id = p.id AND g.is_public AND g.review_status = 'approved' AND g.slug IS NOT NULL
  LEFT JOIN public.game_stats s ON s.game_id = g.id
  WHERE p.id = _creator GROUP BY p.id
$$;

CREATE OR REPLACE FUNCTION public.store_game(_slug text) RETURNS TABLE(id uuid, slug text, title text, prompt text, category text, thumbnail_path text, creator_id uuid, creator_name text, plays bigint, remixes bigint, rating_avg numeric, rating_count integer, created_at timestamptz)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path TO 'public' AS $$
  SELECT g.id, g.slug, g.title, g.prompt, coalesce(g.category, g.genre), g.thumbnail_path, g.owner_id, coalesce(nullif(p.display_name, ''), 'Creator'), coalesce(s.plays, 0), coalesce(s.remixes, 0),
         CASE WHEN coalesce(s.rating_count, 0) = 0 THEN NULL ELSE round(s.rating_sum::numeric / s.rating_count, 2) END, coalesce(s.rating_count, 0), g.created_at
  FROM public.games g LEFT JOIN public.game_stats s ON s.game_id = g.id LEFT JOIN public.profiles p ON p.id = g.owner_id
  WHERE g.slug = _slug AND g.is_public AND g.review_status <> 'blocked'
$$;

-- Actions ----------------------------------------------------------------------------------------------------------------
CREATE OR REPLACE FUNCTION public.store_record_play(_game uuid) RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM public.games WHERE id = _game AND is_public AND review_status <> 'blocked') THEN RETURN; END IF;
  INSERT INTO public.game_stats (game_id, plays, last_played_at) VALUES (_game, 1, now())
  ON CONFLICT (game_id) DO UPDATE SET plays = public.game_stats.plays + 1, last_played_at = now(), updated_at = now();
END $$;

CREATE OR REPLACE FUNCTION public.store_rate(_game uuid, _stars integer) RETURNS TABLE(rating_avg numeric, rating_count integer) LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE uid uuid := auth.uid(); old smallint;
BEGIN
  IF uid IS NULL THEN RAISE EXCEPTION 'sign in to rate' USING ERRCODE = '28000'; END IF;
  IF _stars IS NULL OR _stars < 1 OR _stars > 5 THEN RAISE EXCEPTION 'stars must be 1 to 5' USING ERRCODE = '22023'; END IF;
  IF NOT EXISTS (SELECT 1 FROM public.games WHERE id = _game AND is_public AND review_status = 'approved' AND owner_id <> uid) THEN RAISE EXCEPTION 'this game cannot be rated' USING ERRCODE = '22023'; END IF;
  SELECT stars INTO old FROM public.game_ratings WHERE game_id = _game AND user_id = uid;
  INSERT INTO public.game_ratings (game_id, user_id, stars) VALUES (_game, uid, _stars) ON CONFLICT (game_id, user_id) DO UPDATE SET stars = EXCLUDED.stars, created_at = now();
  INSERT INTO public.game_stats (game_id, rating_sum, rating_count) VALUES (_game, _stars, 1)
  ON CONFLICT (game_id) DO UPDATE SET rating_sum = public.game_stats.rating_sum + _stars - coalesce(old, 0), rating_count = public.game_stats.rating_count + CASE WHEN old IS NULL THEN 1 ELSE 0 END, updated_at = now();
  RETURN QUERY SELECT round(s.rating_sum::numeric / nullif(s.rating_count, 0), 2), s.rating_count FROM public.game_stats s WHERE s.game_id = _game;
END $$;

CREATE OR REPLACE FUNCTION public.store_report(_game uuid, _reason text, _detail text DEFAULT NULL) RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE uid uuid := auth.uid(); n integer;
BEGIN
  IF uid IS NULL THEN RAISE EXCEPTION 'sign in to report' USING ERRCODE = '28000'; END IF;
  IF NOT EXISTS (SELECT 1 FROM public.games WHERE id = _game AND is_public) THEN RAISE EXCEPTION 'game not found' USING ERRCODE = '22023'; END IF;
  IF EXISTS (SELECT 1 FROM public.game_reports WHERE game_id = _game AND reporter_id = uid AND status = 'open') THEN RETURN; END IF;
  INSERT INTO public.game_reports (game_id, reporter_id, reason, detail) VALUES (_game, uid, _reason, nullif(left(btrim(coalesce(_detail, '')), 500), ''));
  -- three open reports from different people pull the game from the store until someone looks at it
  SELECT count(DISTINCT reporter_id) INTO n FROM public.game_reports WHERE game_id = _game AND status = 'open';
  IF n >= 3 THEN UPDATE public.games SET review_status = 'pending', review_flags = review_flags || jsonb_build_array(jsonb_build_object('source', 'reports', 'count', n)) WHERE id = _game AND review_status = 'approved'; END IF;
END $$;

CREATE OR REPLACE FUNCTION public.store_remix(_game uuid) RETURNS TABLE(title text, prompt text, creator_name text) LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
BEGIN
  IF auth.uid() IS NULL THEN RAISE EXCEPTION 'sign in to remix' USING ERRCODE = '28000'; END IF;
  IF NOT EXISTS (SELECT 1 FROM public.games WHERE id = _game AND is_public AND review_status = 'approved') THEN RAISE EXCEPTION 'this game cannot be remixed' USING ERRCODE = '22023'; END IF;
  INSERT INTO public.game_stats (game_id, remixes) VALUES (_game, 1) ON CONFLICT (game_id) DO UPDATE SET remixes = public.game_stats.remixes + 1, updated_at = now();
  RETURN QUERY SELECT g.title, g.prompt, coalesce(nullif(p.display_name, ''), 'Creator') FROM public.games g LEFT JOIN public.profiles p ON p.id = g.owner_id WHERE g.id = _game;
END $$;

-- Review (server only): the publish route calls this with the result of the automated content checks.
CREATE OR REPLACE FUNCTION public.store_apply_review(_game uuid, _status text, _flags jsonb DEFAULT '[]'::jsonb) RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
BEGIN
  IF _status NOT IN ('approved','pending','blocked') THEN RAISE EXCEPTION 'bad review status' USING ERRCODE = '22023'; END IF;
  UPDATE public.games SET review_status = _status, review_flags = coalesce(_flags, '[]'::jsonb), reviewed_at = now() WHERE id = _game;
END $$;

REVOKE ALL ON FUNCTION public.store_record_play(uuid), public.store_rate(uuid, integer), public.store_report(uuid, text, text), public.store_remix(uuid), public.store_apply_review(uuid, text, jsonb), public.games_review_gate() FROM PUBLIC, anon, authenticated;
REVOKE ALL ON FUNCTION public.store_feed(text, text, text, uuid, integer, integer), public.store_categories(), public.store_creator(uuid), public.store_game(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION public.store_feed(text, text, text, uuid, integer, integer), public.store_categories(), public.store_creator(uuid), public.store_game(text), public.store_record_play(uuid) TO anon, authenticated;
GRANT EXECUTE ON FUNCTION public.store_rate(uuid, integer), public.store_report(uuid, text, text), public.store_remix(uuid) TO authenticated;
GRANT EXECUTE ON FUNCTION public.store_apply_review(uuid, text, jsonb) TO service_role;
GRANT EXECUTE ON FUNCTION public.store_feed(text, text, text, uuid, integer, integer), public.store_categories(), public.store_creator(uuid), public.store_game(text) TO service_role;
GRANT EXECUTE ON FUNCTION public.store_record_play(uuid), public.store_rate(uuid, integer), public.store_report(uuid, text, text), public.store_remix(uuid) TO service_role;
