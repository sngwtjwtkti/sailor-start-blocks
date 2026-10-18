REVOKE ALL ON FUNCTION public.profile_wallet(), public.builds_preflight() FROM public, anon, authenticated;
REVOKE ALL ON FUNCTION public.claude_cost(text,bigint,bigint,bigint,bigint), public.ensure_wallet(uuid) FROM public, anon, authenticated;
CREATE POLICY "No direct access" ON public.meter_holds FOR SELECT TO authenticated USING (false);