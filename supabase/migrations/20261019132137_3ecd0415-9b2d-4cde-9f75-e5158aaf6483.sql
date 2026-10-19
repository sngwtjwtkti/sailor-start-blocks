REVOKE ALL ON FUNCTION public.guard_engine_claim() FROM PUBLIC,anon,authenticated;
REVOKE ALL ON FUNCTION public.guard_engine_paid_call() FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.guard_engine_claim() TO service_role;
GRANT EXECUTE ON FUNCTION public.guard_engine_paid_call() TO service_role;
CREATE POLICY "Worker service manages release policy" ON public.engine_release_policy FOR ALL TO service_role USING(true) WITH CHECK(true);
CREATE POLICY "Worker service manages deployment registrations" ON public.engine_workers FOR ALL TO service_role USING(true) WITH CHECK(true);