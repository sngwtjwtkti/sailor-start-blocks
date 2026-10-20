-- Restore only the specific writes the Sailor app needs; plan, credits, status, versions and domains stay server-only.
GRANT INSERT (prompt) ON public.games TO authenticated;
GRANT UPDATE (is_public, liked, slug) ON public.games TO authenticated;
GRANT INSERT (game_id, content) ON public.messages TO authenticated;
GRANT UPDATE (auto_topup, auto_topup_threshold, auto_topup_pack) ON public.profiles TO authenticated;
GRANT ALL ON public.games, public.messages, public.profiles TO service_role;