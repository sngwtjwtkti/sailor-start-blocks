ALTER FUNCTION public.is_sailor_owner() SECURITY INVOKER;
REVOKE ALL ON FUNCTION public.sync_build_message() FROM PUBLIC,anon,authenticated;
GRANT EXECUTE ON FUNCTION public.sync_build_message() TO service_role;