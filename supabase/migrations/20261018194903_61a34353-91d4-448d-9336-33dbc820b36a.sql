CREATE TABLE public.user_roles (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), user_id uuid NOT NULL REFERENCES auth.users(id) ON DELETE CASCADE, role text NOT NULL, created_at timestamptz NOT NULL DEFAULT now(), UNIQUE(user_id,role));
GRANT SELECT ON public.user_roles TO authenticated; GRANT ALL ON public.user_roles TO service_role;
ALTER TABLE public.user_roles ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Read own roles" ON public.user_roles FOR SELECT TO authenticated USING (user_id=auth.uid());
CREATE OR REPLACE FUNCTION public.is_sailor_owner() RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER SET search_path=public AS $$ SELECT EXISTS(SELECT 1 FROM public.user_roles WHERE user_id=auth.uid() AND role='owner') $$;
REVOKE ALL ON FUNCTION public.is_sailor_owner() FROM PUBLIC,anon; GRANT EXECUTE ON FUNCTION public.is_sailor_owner() TO authenticated,service_role;
INSERT INTO public.user_roles(user_id,role) SELECT id,'owner' FROM auth.users WHERE lower(email)='davidstvshow@gmail.com' ON CONFLICT DO NOTHING;
CREATE TABLE public.admin_diagnostics (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), owner_id uuid NOT NULL REFERENCES public.profiles(id), build_id uuid REFERENCES public.builds(id), logs text NOT NULL, report text, status text NOT NULL DEFAULT 'submitted', created_at timestamptz NOT NULL DEFAULT now(), updated_at timestamptz NOT NULL DEFAULT now());
GRANT SELECT ON public.admin_diagnostics TO authenticated; GRANT ALL ON public.admin_diagnostics TO service_role;
ALTER TABLE public.admin_diagnostics ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Owners read diagnostics" ON public.admin_diagnostics FOR SELECT TO authenticated USING(public.is_sailor_owner());
CREATE TRIGGER admin_diagnostics_updated BEFORE UPDATE ON public.admin_diagnostics FOR EACH ROW EXECUTE FUNCTION public.set_updated_at();
CREATE OR REPLACE FUNCTION public.sync_build_message() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ BEGIN
 IF NEW.status='paused' THEN UPDATE public.messages SET state='paused',pending=false,content='Your build is saved. Top up and tap Continue to pick up where I stopped.' WHERE id=NEW.message_id;
 ELSIF NEW.status='failed' THEN UPDATE public.messages SET state='failed',pending=false,content=coalesce(NEW.error,'The build needs a retry.') WHERE id=NEW.message_id;
 ELSIF NEW.status='passed' THEN UPDATE public.messages SET state='done',pending=false WHERE id=NEW.message_id;
 ELSIF NEW.status='queued' AND OLD.status='paused' THEN UPDATE public.messages SET state='running',pending=true,content='Your saved build is queued to continue.' WHERE id=NEW.message_id;
 END IF; RETURN NEW; END $$;
CREATE TRIGGER build_message_status AFTER UPDATE OF status ON public.builds FOR EACH ROW WHEN(OLD.status IS DISTINCT FROM NEW.status) EXECUTE FUNCTION public.sync_build_message();