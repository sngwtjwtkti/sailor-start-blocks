CREATE OR REPLACE FUNCTION public.validate_game_hosting()
RETURNS trigger LANGUAGE plpgsql SET search_path = public AS $$
BEGIN
  IF NEW.slug IS NOT NULL THEN
    NEW.slug := lower(NEW.slug);
    IF NEW.slug !~ '^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$' OR NEW.slug IN ('www','api','app','play','g','admin','domains','mail') THEN
      RAISE EXCEPTION 'Invalid name: use 3-40 letters, numbers or dashes';
    END IF;
  END IF;
  IF NEW.custom_domain IS NOT NULL THEN
    NEW.custom_domain := lower(NEW.custom_domain);
  END IF;
  -- Domains are only managed by Sailor's server, never directly by signed-in users.
  IF current_user IN ('authenticated','anon') THEN
    IF TG_OP = 'INSERT' THEN
      NEW.custom_domain := NULL; NEW.domain_status := 'none'; NEW.cf_hostname_id := NULL;
    ELSE
      NEW.custom_domain := OLD.custom_domain; NEW.domain_status := OLD.domain_status; NEW.cf_hostname_id := OLD.cf_hostname_id;
    END IF;
  END IF;
  RETURN NEW;
END $$;