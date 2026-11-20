-- Generated 3D models are paid provider calls: priced per operation, held before the call, charged after, at the same markup as Claude.
CREATE TABLE IF NOT EXISTS public.asset_rates (
  provider text NOT NULL,
  op text NOT NULL,
  usd numeric NOT NULL CHECK (usd >= 0),
  PRIMARY KEY (provider, op)
);
-- Tripo list prices with headroom: textured PBR model; character = model + rig + animation retarget.
INSERT INTO public.asset_rates VALUES ('tripo','model',0.40), ('tripo','character',0.90)
  ON CONFLICT (provider, op) DO NOTHING;
ALTER TABLE public.asset_rates ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON public.asset_rates FROM anon, authenticated;
GRANT SELECT ON public.asset_rates TO authenticated;
GRANT ALL ON public.asset_rates TO service_role;
CREATE POLICY "Signed-in read asset rates" ON public.asset_rates FOR SELECT TO authenticated USING (true);

CREATE OR REPLACE FUNCTION public.meter_asset_begin(_build uuid, _provider text, _op text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE u uuid; e economics; usd numeric; worst numeric; w wallets; hid uuid;
BEGIN
  SELECT owner_id INTO u FROM builds WHERE id=_build;
  IF u IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  SELECT r.usd INTO usd FROM asset_rates r WHERE r.provider=_provider AND r.op=_op;
  IF usd IS NULL THEN RETURN jsonb_build_object('ok',false,'reason','no price for '||_provider||'/'||_op); END IF;
  PERFORM ensure_wallet(u);
  SELECT * INTO e FROM economics;
  worst := usd * e.markup / e.credit_usd;
  IF is_unlimited(u) THEN
    INSERT INTO meter_holds(user_id, build_id, amount) VALUES (u,_build,0) RETURNING id INTO hid;
    RETURN jsonb_build_object('ok',true,'hold',hid,'held',0,'unlimited',true);
  END IF;
  SELECT * INTO w FROM wallets WHERE user_id=u FOR UPDATE;
  IF w.balance - w.held < worst THEN
    RETURN jsonb_build_object('ok',false,'needed',round(worst,4),'available',round(w.balance-w.held,4));
  END IF;
  UPDATE wallets SET held = held + worst, updated_at=now() WHERE user_id=u;
  INSERT INTO meter_holds(user_id, build_id, amount) VALUES (u,_build,worst) RETURNING id INTO hid;
  RETURN jsonb_build_object('ok',true,'hold',hid,'held',round(worst,4));
END $$;

CREATE OR REPLACE FUNCTION public.meter_asset_end(_build uuid, _hold uuid, _provider text, _op text) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE b builds; e economics; cost numeric; price numeric; credits numeric; h numeric; bal numeric; unl boolean;
BEGIN
  SELECT * INTO b FROM builds WHERE id=_build;
  IF b.id IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  DELETE FROM meter_holds WHERE id=_hold AND build_id=_build RETURNING amount INTO h;
  IF h IS NULL THEN RETURN jsonb_build_object('charged',0,'duplicate',true); END IF;
  SELECT * INTO e FROM economics;
  SELECT r.usd INTO cost FROM asset_rates r WHERE r.provider=_provider AND r.op=_op;
  unl := is_unlimited(b.owner_id);
  price := coalesce(cost,0) * e.markup; credits := CASE WHEN unl THEN 0 ELSE price / e.credit_usd END;
  UPDATE wallets SET balance = balance - credits, held = greatest(held - h,0), lifetime_spent = lifetime_spent + credits, updated_at=now()
    WHERE user_id=b.owner_id RETURNING balance INTO bal;
  INSERT INTO credit_ledger(user_id, delta, kind, build_id, game_id, model, tokens, cost_usd, price_usd, note)
    VALUES (b.owner_id, -credits, 'usage', _build, b.game_id, _provider||':'||_op, '{}'::jsonb, cost, CASE WHEN unl THEN 0 ELSE price END,
      CASE WHEN unl THEN 'Testing account (free)' ELSE 'Custom 3D model' END);
  UPDATE builds SET credits_spent = credits_spent + credits, cost_usd = cost_usd + coalesce(cost,0) WHERE id=_build;
  RETURN jsonb_build_object('charged',round(credits,4),'cost_usd',cost,'balance',round(bal,4));
END $$;

REVOKE ALL ON FUNCTION public.meter_asset_begin(uuid,text,text), public.meter_asset_end(uuid,uuid,text,text) FROM public, anon, authenticated;
GRANT EXECUTE ON FUNCTION public.meter_asset_begin(uuid,text,text), public.meter_asset_end(uuid,uuid,text,text) TO service_role;
