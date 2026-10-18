CREATE TABLE public.unlimited_accounts (
  user_id uuid PRIMARY KEY REFERENCES public.profiles(id) ON DELETE CASCADE,
  note text,
  created_at timestamptz NOT NULL DEFAULT now()
);
GRANT ALL ON public.unlimited_accounts TO service_role;
ALTER TABLE public.unlimited_accounts ENABLE ROW LEVEL SECURITY;

CREATE OR REPLACE FUNCTION public.is_unlimited(_user uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public AS $$
  SELECT EXISTS (SELECT 1 FROM unlimited_accounts WHERE user_id = _user)
$$;
REVOKE EXECUTE ON FUNCTION public.is_unlimited(uuid) FROM PUBLIC, anon, authenticated;

CREATE OR REPLACE FUNCTION public.builds_preflight() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $function$
DECLARE avail numeric;
BEGIN
  PERFORM ensure_wallet(NEW.owner_id);
  IF is_unlimited(NEW.owner_id) THEN RETURN NEW; END IF;
  SELECT balance - held INTO avail FROM wallets WHERE user_id=NEW.owner_id;
  IF coalesce(avail,0) <= 0 THEN RAISE EXCEPTION 'OUT_OF_CREDITS: top up your credits to build'; END IF;
  RETURN NEW;
END $function$;

CREATE OR REPLACE FUNCTION public.meter_begin(_build uuid, _model text, _in_est bigint, _max_out bigint) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $function$
DECLARE u uuid; e economics; worst numeric; w wallets; hid uuid;
BEGIN
  SELECT owner_id INTO u FROM builds WHERE id=_build;
  IF u IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  PERFORM ensure_wallet(u);
  SELECT * INTO e FROM economics;
  worst := claude_cost(_model, _in_est, _max_out, 0, 0) * e.markup / e.credit_usd;
  IF is_unlimited(u) THEN
    INSERT INTO meter_holds(user_id, build_id, amount) VALUES (u,_build,0) RETURNING id INTO hid;
    RETURN jsonb_build_object('ok',true,'hold',hid,'held',0,'available',999999,'unlimited',true);
  END IF;
  SELECT * INTO w FROM wallets WHERE user_id=u FOR UPDATE;
  IF w.balance - w.held < worst THEN
    RETURN jsonb_build_object('ok',false,'needed',round(worst,4),'available',round(w.balance-w.held,4));
  END IF;
  UPDATE wallets SET held = held + worst, updated_at=now() WHERE user_id=u;
  INSERT INTO meter_holds(user_id, build_id, amount) VALUES (u,_build,worst) RETURNING id INTO hid;
  RETURN jsonb_build_object('ok',true,'hold',hid,'held',round(worst,4),'available',round(w.balance-w.held-worst,4));
END $function$;

CREATE OR REPLACE FUNCTION public.meter_end(_build uuid, _hold uuid, _model text, _in bigint, _out bigint, _cw bigint, _cr bigint) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $function$
DECLARE b builds; e economics; cost numeric; price numeric; credits numeric; h numeric; bal numeric; unl boolean;
BEGIN
  SELECT * INTO b FROM builds WHERE id=_build;
  IF b.id IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  SELECT * INTO e FROM economics;
  unl := is_unlimited(b.owner_id);
  cost := claude_cost(_model,_in,_out,_cw,_cr);
  price := cost * e.markup; credits := CASE WHEN unl THEN 0 ELSE price / e.credit_usd END;
  DELETE FROM meter_holds WHERE id=_hold AND build_id=_build RETURNING amount INTO h;
  UPDATE wallets SET balance = balance - credits, held = greatest(held - coalesce(h,0),0), lifetime_spent = lifetime_spent + credits, updated_at=now()
    WHERE user_id=b.owner_id RETURNING balance INTO bal;
  INSERT INTO credit_ledger(user_id, delta, kind, build_id, game_id, model, tokens, cost_usd, price_usd, note)
    VALUES (b.owner_id, -credits, 'usage', _build, b.game_id, _model,
      jsonb_build_object('input',_in,'output',_out,'cache_write',_cw,'cache_read',_cr), cost, CASE WHEN unl THEN 0 ELSE price END,
      CASE WHEN unl THEN 'Testing account (free)' END);
  UPDATE builds SET credits_spent = credits_spent + credits, cost_usd = cost_usd + cost WHERE id=_build;
  RETURN jsonb_build_object('charged',round(credits,4),'cost_usd',cost,'balance',round(bal,4));
END $function$;

CREATE OR REPLACE FUNCTION public.meter_compute(_build uuid, _seconds numeric) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $function$
DECLARE b builds; e economics; cost numeric; credits numeric;
BEGIN
  SELECT * INTO b FROM builds WHERE id=_build; IF b.id IS NULL OR coalesce(_seconds,0) <= 0 THEN RETURN; END IF;
  SELECT * INTO e FROM economics;
  cost := _seconds/60.0 * e.compute_usd_per_min;
  credits := CASE WHEN is_unlimited(b.owner_id) THEN 0 ELSE cost * e.markup / e.credit_usd END;
  UPDATE wallets SET balance = balance - credits, lifetime_spent = lifetime_spent + credits, updated_at=now() WHERE user_id=b.owner_id;
  INSERT INTO credit_ledger(user_id, delta, kind, build_id, game_id, tokens, cost_usd, price_usd, note)
    VALUES (b.owner_id, -credits, 'compute', _build, b.game_id, jsonb_build_object('seconds',_seconds), cost, CASE WHEN credits=0 THEN 0 ELSE cost*e.markup END, 'Playtesting time');
  UPDATE builds SET credits_spent = credits_spent + credits, cost_usd = cost_usd + cost WHERE id=_build;
END $function$;

INSERT INTO public.unlimited_accounts(user_id, note)
SELECT id, 'Testing account' FROM auth.users WHERE email='davidstvshow@gmail.com'
ON CONFLICT DO NOTHING;

UPDATE public.profiles SET plan='creator'
WHERE id IN (SELECT id FROM auth.users WHERE email='davidstvshow@gmail.com');