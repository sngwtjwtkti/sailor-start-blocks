ALTER TYPE public.build_status ADD VALUE IF NOT EXISTS 'paused';

CREATE TABLE public.economics (
  id boolean PRIMARY KEY DEFAULT true CHECK (id),
  credit_usd numeric NOT NULL DEFAULT 0.10,
  markup numeric NOT NULL DEFAULT 2.5,
  signup_credits numeric NOT NULL DEFAULT 50,
  compute_usd_per_min numeric NOT NULL DEFAULT 0.01,
  fallback_model text NOT NULL DEFAULT 'claude-opus-4-0',
  updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO public.economics DEFAULT VALUES;
GRANT SELECT ON public.economics TO anon, authenticated;
GRANT ALL ON public.economics TO service_role;
ALTER TABLE public.economics ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Anyone reads pricing" ON public.economics FOR SELECT TO anon, authenticated USING (true);

CREATE TABLE public.model_rates (
  prefix text PRIMARY KEY,
  input_usd_mtok numeric NOT NULL,
  output_usd_mtok numeric NOT NULL,
  cache_write_usd_mtok numeric NOT NULL,
  cache_read_usd_mtok numeric NOT NULL,
  updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO public.model_rates VALUES
 ('claude-opus-4-0',15,75,18.75,1.5,now()),
 ('claude-opus-4-1',15,75,18.75,1.5,now()),
 ('claude-opus-4',5,25,6.25,0.5,now()),
 ('claude-3-opus',15,75,18.75,1.5,now()),
 ('claude-sonnet',3,15,3.75,0.3,now()),
 ('claude-3-7-sonnet',3,15,3.75,0.3,now()),
 ('claude-3-5-sonnet',3,15,3.75,0.3,now()),
 ('claude-haiku-4',1,5,1.25,0.1,now()),
 ('claude-3-5-haiku',0.8,4,1,0.08,now());
GRANT SELECT ON public.model_rates TO authenticated;
GRANT ALL ON public.model_rates TO service_role;
ALTER TABLE public.model_rates ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Signed-in read rates" ON public.model_rates FOR SELECT TO authenticated USING (true);

CREATE TABLE public.credit_packs (
  id text PRIMARY KEY,
  name text NOT NULL,
  credits numeric NOT NULL,
  price_usd numeric NOT NULL,
  price_id text,
  sort integer NOT NULL DEFAULT 0,
  active boolean NOT NULL DEFAULT true
);
INSERT INTO public.credit_packs(id,name,credits,price_usd,sort) VALUES
 ('pack_100','Starter',100,10,1),('pack_275','Creator',275,25,2),('pack_600','Studio',600,50,3),('pack_1300','Pro Studio',1300,100,4);
GRANT SELECT ON public.credit_packs TO anon, authenticated;
GRANT ALL ON public.credit_packs TO service_role;
ALTER TABLE public.credit_packs ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Anyone reads packs" ON public.credit_packs FOR SELECT TO anon, authenticated USING (active);

CREATE TABLE public.wallets (
  user_id uuid PRIMARY KEY REFERENCES public.profiles(id) ON DELETE CASCADE,
  balance numeric NOT NULL DEFAULT 0,
  held numeric NOT NULL DEFAULT 0,
  lifetime_purchased numeric NOT NULL DEFAULT 0,
  lifetime_spent numeric NOT NULL DEFAULT 0,
  updated_at timestamptz NOT NULL DEFAULT now()
);
GRANT SELECT ON public.wallets TO authenticated;
GRANT ALL ON public.wallets TO service_role;
ALTER TABLE public.wallets ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Own wallet: read" ON public.wallets FOR SELECT TO authenticated USING (user_id = (select auth.uid()));
ALTER PUBLICATION supabase_realtime ADD TABLE public.wallets;

CREATE TABLE public.credit_ledger (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid NOT NULL,
  delta numeric NOT NULL,
  kind text NOT NULL,
  build_id uuid,
  game_id uuid,
  model text,
  tokens jsonb,
  cost_usd numeric NOT NULL DEFAULT 0,
  price_usd numeric NOT NULL DEFAULT 0,
  ref text UNIQUE,
  note text,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX credit_ledger_user ON public.credit_ledger(user_id, created_at DESC);
CREATE INDEX credit_ledger_build ON public.credit_ledger(build_id);
GRANT SELECT ON public.credit_ledger TO authenticated;
GRANT ALL ON public.credit_ledger TO service_role;
ALTER TABLE public.credit_ledger ENABLE ROW LEVEL SECURITY;
CREATE POLICY "Own ledger: read" ON public.credit_ledger FOR SELECT TO authenticated USING (user_id = (select auth.uid()));

CREATE TABLE public.meter_holds (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid NOT NULL,
  build_id uuid NOT NULL,
  amount numeric NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);
GRANT ALL ON public.meter_holds TO service_role;
ALTER TABLE public.meter_holds ENABLE ROW LEVEL SECURITY;

ALTER TABLE public.builds
  ADD COLUMN credits_spent numeric NOT NULL DEFAULT 0,
  ADD COLUMN cost_usd numeric NOT NULL DEFAULT 0,
  ADD COLUMN checkpoint_path text,
  ADD COLUMN paused_at timestamptz;

-- Wallet for every creator, with the welcome gift.
CREATE OR REPLACE FUNCTION public.ensure_wallet(_user uuid) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE gift numeric;
BEGIN
  IF EXISTS(SELECT 1 FROM wallets WHERE user_id=_user) THEN RETURN; END IF;
  SELECT signup_credits INTO gift FROM economics;
  INSERT INTO wallets(user_id, balance) VALUES (_user, coalesce(gift,0)) ON CONFLICT DO NOTHING;
  IF FOUND AND coalesce(gift,0) > 0 THEN
    INSERT INTO credit_ledger(user_id, delta, kind, ref, note) VALUES (_user, gift, 'grant', 'signup:'||_user, 'Welcome credits') ON CONFLICT DO NOTHING;
  END IF;
END $$;
REVOKE ALL ON FUNCTION public.ensure_wallet(uuid) FROM public, anon, authenticated;

CREATE OR REPLACE FUNCTION public.profile_wallet() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
BEGIN PERFORM public.ensure_wallet(NEW.id); RETURN NEW; END $$;
CREATE TRIGGER profiles_wallet AFTER INSERT ON public.profiles FOR EACH ROW EXECUTE FUNCTION public.profile_wallet();
SELECT public.ensure_wallet(id) FROM public.profiles;

-- Exact USD cost of one Claude response.
CREATE OR REPLACE FUNCTION public.claude_cost(_model text, _in bigint, _out bigint, _cw bigint, _cr bigint) RETURNS numeric
LANGUAGE sql STABLE SECURITY DEFINER SET search_path TO 'public' AS $$
  WITH r AS (
    SELECT * FROM model_rates WHERE coalesce(_model,'') LIKE prefix||'%' ORDER BY length(prefix) DESC LIMIT 1
  ), f AS (
    SELECT * FROM model_rates WHERE prefix = (SELECT fallback_model FROM economics)
  ), x AS (SELECT * FROM r UNION ALL SELECT * FROM f WHERE NOT EXISTS(SELECT 1 FROM r) LIMIT 1)
  SELECT (coalesce(_in,0)*input_usd_mtok + coalesce(_out,0)*output_usd_mtok + coalesce(_cw,0)*cache_write_usd_mtok + coalesce(_cr,0)*cache_read_usd_mtok)/1000000.0 FROM x
$$;
REVOKE ALL ON FUNCTION public.claude_cost(text,bigint,bigint,bigint,bigint) FROM public, anon, authenticated;

-- Before a Claude call: reserve the worst-case price. Never lets a call start that the wallet can't fully pay.
CREATE OR REPLACE FUNCTION public.meter_begin(_build uuid, _model text, _in_est bigint, _max_out bigint) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE u uuid; e economics; worst numeric; w wallets; hid uuid;
BEGIN
  SELECT owner_id INTO u FROM builds WHERE id=_build;
  IF u IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  PERFORM ensure_wallet(u);
  SELECT * INTO e FROM economics;
  worst := claude_cost(_model, _in_est, _max_out, 0, 0) * e.markup / e.credit_usd;
  SELECT * INTO w FROM wallets WHERE user_id=u FOR UPDATE;
  IF w.balance - w.held < worst THEN
    RETURN jsonb_build_object('ok',false,'needed',round(worst,4),'available',round(w.balance-w.held,4));
  END IF;
  UPDATE wallets SET held = held + worst, updated_at=now() WHERE user_id=u;
  INSERT INTO meter_holds(user_id, build_id, amount) VALUES (u,_build,worst) RETURNING id INTO hid;
  RETURN jsonb_build_object('ok',true,'hold',hid,'held',round(worst,4),'available',round(w.balance-w.held-worst,4));
END $$;

-- After a Claude call: release its hold and charge the exact tokens used.
CREATE OR REPLACE FUNCTION public.meter_end(_build uuid, _hold uuid, _model text, _in bigint, _out bigint, _cw bigint, _cr bigint) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE b builds; e economics; cost numeric; price numeric; credits numeric; h numeric; bal numeric;
BEGIN
  SELECT * INTO b FROM builds WHERE id=_build;
  IF b.id IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  SELECT * INTO e FROM economics;
  cost := claude_cost(_model,_in,_out,_cw,_cr);
  price := cost * e.markup; credits := price / e.credit_usd;
  DELETE FROM meter_holds WHERE id=_hold AND build_id=_build RETURNING amount INTO h;
  UPDATE wallets SET balance = balance - credits, held = greatest(held - coalesce(h,0),0), lifetime_spent = lifetime_spent + credits, updated_at=now()
    WHERE user_id=b.owner_id RETURNING balance INTO bal;
  INSERT INTO credit_ledger(user_id, delta, kind, build_id, game_id, model, tokens, cost_usd, price_usd)
    VALUES (b.owner_id, -credits, 'usage', _build, b.game_id, _model,
      jsonb_build_object('input',_in,'output',_out,'cache_write',_cw,'cache_read',_cr), cost, price);
  UPDATE builds SET credits_spent = credits_spent + credits, cost_usd = cost_usd + cost WHERE id=_build;
  RETURN jsonb_build_object('charged',round(credits,4),'cost_usd',cost,'balance',round(bal,4));
END $$;

-- Charge browser/worker time at the end of a build (or a pause).
CREATE OR REPLACE FUNCTION public.meter_compute(_build uuid, _seconds numeric) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE b builds; e economics; cost numeric; credits numeric;
BEGIN
  SELECT * INTO b FROM builds WHERE id=_build; IF b.id IS NULL OR coalesce(_seconds,0) <= 0 THEN RETURN; END IF;
  SELECT * INTO e FROM economics;
  cost := _seconds/60.0 * e.compute_usd_per_min; credits := cost * e.markup / e.credit_usd;
  UPDATE wallets SET balance = balance - credits, lifetime_spent = lifetime_spent + credits, updated_at=now() WHERE user_id=b.owner_id;
  INSERT INTO credit_ledger(user_id, delta, kind, build_id, game_id, tokens, cost_usd, price_usd, note)
    VALUES (b.owner_id, -credits, 'compute', _build, b.game_id, jsonb_build_object('seconds',_seconds), cost, cost*e.markup, 'Playtesting time');
  UPDATE builds SET credits_spent = credits_spent + credits, cost_usd = cost_usd + cost WHERE id=_build;
END $$;

-- Release any leftover holds for a build (crash safety).
CREATE OR REPLACE FUNCTION public.meter_release(_build uuid) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE r record;
BEGIN
  FOR r IN DELETE FROM meter_holds WHERE build_id=_build RETURNING user_id, amount LOOP
    UPDATE wallets SET held = greatest(held - r.amount,0) WHERE user_id=r.user_id;
  END LOOP;
END $$;

-- Idempotent credit grant (purchases, refunds, gifts). Same ref never pays twice.
CREATE OR REPLACE FUNCTION public.grant_credits(_user uuid, _credits numeric, _kind text, _ref text, _price_usd numeric DEFAULT 0, _note text DEFAULT NULL) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
BEGIN
  PERFORM ensure_wallet(_user);
  INSERT INTO credit_ledger(user_id, delta, kind, ref, price_usd, note) VALUES (_user,_credits,_kind,_ref,_price_usd,_note) ON CONFLICT (ref) DO NOTHING;
  IF NOT FOUND THEN RETURN false; END IF;
  UPDATE wallets SET balance = balance + _credits,
    lifetime_purchased = lifetime_purchased + CASE WHEN _kind='purchase' THEN _credits ELSE 0 END, updated_at=now() WHERE user_id=_user;
  RETURN true;
END $$;

REVOKE ALL ON FUNCTION public.meter_begin(uuid,text,bigint,bigint), public.meter_end(uuid,uuid,text,bigint,bigint,bigint,bigint),
  public.meter_compute(uuid,numeric), public.meter_release(uuid), public.grant_credits(uuid,numeric,text,text,numeric,text) FROM public, anon, authenticated;
GRANT EXECUTE ON FUNCTION public.meter_begin(uuid,text,bigint,bigint), public.meter_end(uuid,uuid,text,bigint,bigint,bigint,bigint),
  public.meter_compute(uuid,numeric), public.meter_release(uuid), public.grant_credits(uuid,numeric,text,text,numeric,text), public.ensure_wallet(uuid), public.claude_cost(text,bigint,bigint,bigint,bigint) TO service_role;

-- Pre-flight: no build starts with an empty wallet.
CREATE OR REPLACE FUNCTION public.builds_preflight() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE avail numeric;
BEGIN
  PERFORM ensure_wallet(NEW.owner_id);
  SELECT balance - held INTO avail FROM wallets WHERE user_id=NEW.owner_id;
  IF coalesce(avail,0) <= 0 THEN RAISE EXCEPTION 'OUT_OF_CREDITS: top up your credits to build'; END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER builds_preflight BEFORE INSERT ON public.builds FOR EACH ROW EXECUTE FUNCTION public.builds_preflight();

-- Creator taps "Continue" after topping up: the paused build goes back in the queue and resumes from its checkpoint.
CREATE OR REPLACE FUNCTION public.resume_build(_build uuid) RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path TO 'public' AS $$
DECLARE b builds; avail numeric;
BEGIN
  SELECT * INTO b FROM builds WHERE id=_build AND owner_id=auth.uid();
  IF b.id IS NULL THEN RAISE EXCEPTION 'build not found'; END IF;
  IF b.status <> 'paused' THEN RETURN jsonb_build_object('ok',false,'reason','not paused'); END IF;
  SELECT balance - held INTO avail FROM wallets WHERE user_id=b.owner_id;
  IF coalesce(avail,0) <= 0 THEN RETURN jsonb_build_object('ok',false,'reason','OUT_OF_CREDITS'); END IF;
  UPDATE builds SET status='queued', started_at=NULL WHERE id=_build;
  UPDATE messages SET state='running', content='Continuing where I left off' WHERE id=b.message_id;
  UPDATE games SET status='building' WHERE id=b.game_id AND status<>'ready';
  RETURN jsonb_build_object('ok',true);
END $$;
REVOKE ALL ON FUNCTION public.resume_build(uuid) FROM public, anon;
GRANT EXECUTE ON FUNCTION public.resume_build(uuid) TO authenticated;