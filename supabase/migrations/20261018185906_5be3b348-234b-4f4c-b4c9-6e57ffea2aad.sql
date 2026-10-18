ALTER TABLE public.profiles
  ADD COLUMN IF NOT EXISTS auto_topup boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS auto_topup_threshold numeric NOT NULL DEFAULT 20,
  ADD COLUMN IF NOT EXISTS auto_topup_pack text;