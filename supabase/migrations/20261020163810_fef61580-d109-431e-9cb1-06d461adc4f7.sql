ALTER TABLE public.builds ADD COLUMN image_ids uuid[] NOT NULL DEFAULT '{}';
CREATE FUNCTION public.bind_build_images() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=public AS $$ BEGIN
 SELECT coalesce(m.image_ids,'{}'::uuid[]) INTO NEW.image_ids FROM public.messages m WHERE m.game_id=NEW.game_id AND m.owner_id=NEW.owner_id AND m.role='user' AND (NEW.request IS NULL OR m.content=NEW.request) ORDER BY m.seq DESC LIMIT 1;
 NEW.image_ids:=coalesce(NEW.image_ids,'{}'::uuid[]); RETURN NEW; END $$;
REVOKE ALL ON FUNCTION public.bind_build_images() FROM PUBLIC,anon,authenticated;
CREATE TRIGGER builds_bind_images BEFORE INSERT ON public.builds FOR EACH ROW EXECUTE FUNCTION public.bind_build_images();
ALTER TABLE public.credit_ledger ADD COLUMN payment_currency text, ADD COLUMN payment_amount_minor bigint;