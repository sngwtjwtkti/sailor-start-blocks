CREATE TABLE public.legal_documents (
 slug text PRIMARY KEY CHECK (slug IN ('terms','privacy')),
 title text NOT NULL CHECK (length(trim(title)) BETWEEN 1 AND 160),
 body text NOT NULL DEFAULT '' CHECK (length(body)<=200000),
 published boolean NOT NULL DEFAULT false,
 created_at timestamptz NOT NULL DEFAULT now(),
 updated_at timestamptz NOT NULL DEFAULT now(),
 CONSTRAINT legal_publish_content CHECK (NOT published OR length(trim(body))>0)
);
GRANT SELECT ON public.legal_documents TO anon;
GRANT SELECT, UPDATE ON public.legal_documents TO authenticated;
GRANT ALL ON public.legal_documents TO service_role;
ALTER TABLE public.legal_documents ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Published legal pages are readable" ON public.legal_documents FOR SELECT TO anon,authenticated USING (published);
CREATE POLICY "Owner reads legal drafts" ON public.legal_documents FOR SELECT TO authenticated USING (public.is_sailor_owner());
CREATE POLICY "Owner edits legal pages" ON public.legal_documents FOR UPDATE TO authenticated USING (public.is_sailor_owner()) WITH CHECK (public.is_sailor_owner());
CREATE TRIGGER legal_documents_updated BEFORE UPDATE ON public.legal_documents FOR EACH ROW EXECUTE FUNCTION public.set_updated_at();
INSERT INTO public.legal_documents(slug,title,body,published) VALUES ('terms','Terms of Service','',false),('privacy','Privacy Policy','',false);