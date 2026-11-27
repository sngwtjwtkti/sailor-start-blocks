-- Sailor character asset jobs: isolated from playable game builds.
-- Pricing and worker release approval are deliberately disabled until reviewed.

create table if not exists public.character_asset_pricing (
  id boolean primary key default true check (id),
  enabled boolean not null default false,
  version text not null default 'character-assets-v1',
  price_credits numeric,
  max_hold_credits numeric,
  price_usd numeric,
  updated_at timestamptz not null default now(),
  constraint character_asset_pricing_disabled_or_valid check (
    not enabled or (
      price_credits is not null and price_credits > 0
      and max_hold_credits is not null and max_hold_credits >= price_credits
      and price_usd is not null and price_usd >= 0
    )
  )
);
insert into public.character_asset_pricing(id, enabled)
values (true, false)
on conflict (id) do nothing;

create table if not exists public.character_engine_release_policy (
  id boolean primary key default true check (id),
  expected_release text,
  updated_at timestamptz not null default now()
);
insert into public.character_engine_release_policy(id, expected_release)
values (true, null)
on conflict (id) do nothing;

create table if not exists public.character_engine_workers (
  worker text primary key,
  release text not null,
  version text not null,
  updated_at timestamptz not null default now()
);

create table if not exists public.character_asset_jobs (
  id uuid primary key default gen_random_uuid(),
  owner_id uuid not null references public.profiles(id) on delete cascade,
  idempotency_key text not null,
  prompt text not null check (char_length(prompt) between 1 and 4000),
  cells integer not null default 96 check (cells between 32 and 128),
  actions jsonb not null default '[]'::jsonb
    check (case when jsonb_typeof(actions) = 'array' then jsonb_array_length(actions) <= 6 else false end),
  status text not null default 'queued'
    check (status in ('queued','running','succeeded','failed','cancelled')),
  attempts integer not null default 0 check (attempts >= 0),
  max_attempts integer not null default 3 check (max_attempts between 1 and 5),
  worker text,
  release text,
  lease_expires_at timestamptz,
  heartbeat_at timestamptz,
  cancel_requested boolean not null default false,
  progress integer not null default 0 check (progress between 0 and 100),
  error_code text,
  price_credits numeric not null default 0 check (price_credits >= 0),
  max_hold_credits numeric not null default 0 check (max_hold_credits >= price_credits),
  price_usd numeric not null default 0 check (price_usd >= 0),
  pricing_version text not null,
  artifact_path text,
  artifact_sha256 text,
  artifact_bytes bigint,
  artifact_metadata jsonb,
  compute_ms bigint,
  cost_usd numeric,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  started_at timestamptz,
  completed_at timestamptz,
  settled_at timestamptz,
  unique (owner_id, idempotency_key),
  constraint character_asset_artifact_hash_valid check (
    artifact_sha256 is null or artifact_sha256 ~ '^[0-9a-f]{64}$'
  ),
  constraint character_asset_artifact_size_valid check (
    artifact_bytes is null or artifact_bytes between 1 and 134217728
  )
);

create index if not exists character_asset_jobs_queue_idx
  on public.character_asset_jobs(status, created_at)
  where status in ('queued','running');
create index if not exists character_asset_jobs_owner_idx
  on public.character_asset_jobs(owner_id, created_at desc);

create table if not exists public.character_asset_holds (
  id uuid primary key default gen_random_uuid(),
  job_id uuid not null unique references public.character_asset_jobs(id) on delete cascade,
  owner_id uuid not null references public.profiles(id) on delete cascade,
  amount numeric not null check (amount >= 0),
  status text not null default 'held' check (status in ('held','released','settled')),
  created_at timestamptz not null default now(),
  completed_at timestamptz
);

create table if not exists public.character_assets (
  id uuid primary key default gen_random_uuid(),
  owner_id uuid not null references public.profiles(id) on delete cascade,
  job_id uuid not null unique references public.character_asset_jobs(id) on delete restrict,
  object_path text not null unique,
  sha256 text not null check (sha256 ~ '^[0-9a-f]{64}$'),
  byte_size bigint not null check (byte_size between 1 and 134217728),
  schema_version integer not null check (schema_version = 1),
  metadata jsonb not null,
  created_at timestamptz not null default now()
);
create index if not exists character_assets_owner_idx
  on public.character_assets(owner_id, created_at desc);

alter table public.character_asset_pricing enable row level security;
alter table public.character_engine_release_policy enable row level security;
alter table public.character_engine_workers enable row level security;
alter table public.character_asset_jobs enable row level security;
alter table public.character_asset_holds enable row level security;
alter table public.character_assets enable row level security;

drop policy if exists "Own character asset jobs: read" on public.character_asset_jobs;
create policy "Own character asset jobs: read"
  on public.character_asset_jobs for select to authenticated
  using (owner_id = (select auth.uid()));
drop policy if exists "Own character assets: read" on public.character_assets;
create policy "Own character assets: read"
  on public.character_assets for select to authenticated
  using (owner_id = (select auth.uid()));

revoke all on public.character_asset_pricing from anon, authenticated, service_role;
revoke all on public.character_engine_release_policy from anon, authenticated, service_role;
revoke all on public.character_engine_workers from anon, authenticated, service_role;
revoke all on public.character_asset_jobs from anon, authenticated, service_role;
revoke all on public.character_asset_holds from anon, authenticated, service_role;
revoke all on public.character_assets from anon, authenticated, service_role;
grant select on public.character_asset_jobs, public.character_assets to authenticated;
-- Workers can heartbeat themselves, but cannot approve their own release or alter pricing.
grant select, insert, update on public.character_engine_workers to service_role;

insert into storage.buckets(id, name, public, file_size_limit, allowed_mime_types)
values ('character-assets', 'character-assets', false, 134217728, array['application/json']::text[])
on conflict (id) do nothing;

drop policy if exists "Owners read own character assets" on storage.objects;
create policy "Owners read own character assets"
  on storage.objects for select to authenticated
  using (
    bucket_id = 'character-assets'
    and (storage.foldername(name))[1] = (select auth.uid())::text
  );

create or replace function public._release_character_asset_hold(_job uuid, _final_status text)
returns void
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare h public.character_asset_holds;
begin
  select * into h from public.character_asset_holds where job_id = _job for update;
  if not found or h.status <> 'held' then return; end if;
  update public.wallets
    set held = greatest(held - h.amount, 0), updated_at = now()
    where user_id = h.owner_id;
  update public.character_asset_holds
    set status = _final_status, completed_at = now()
    where id = h.id;
end;
$$;

create or replace function public.create_character_asset_job(
  p_prompt text,
  p_cells integer default 96,
  p_actions jsonb default '[]'::jsonb,
  p_idempotency_key text default null
)
returns jsonb
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare
  v_owner uuid := auth.uid();
  v_wallet public.wallets;
  v_pricing public.character_asset_pricing;
  v_existing public.character_asset_jobs;
  v_job public.character_asset_jobs;
  v_hold numeric;
  v_price numeric;
  v_price_usd numeric;
begin
  if v_owner is null then raise exception 'AUTH_REQUIRED'; end if;
  if p_prompt is null or char_length(btrim(p_prompt)) not between 1 and 4000 then raise exception 'INVALID_PROMPT'; end if;
  if p_cells is null or p_cells not between 32 and 128 then raise exception 'INVALID_CELLS'; end if;
  if p_actions is null then raise exception 'INVALID_ACTIONS'; end if;
  if jsonb_typeof(p_actions) <> 'array' then raise exception 'INVALID_ACTIONS'; end if;
  if jsonb_array_length(p_actions) > 6 then raise exception 'INVALID_ACTIONS'; end if;
  if exists (
    select 1 from jsonb_array_elements(p_actions) e
    where jsonb_typeof(e.value) <> 'string' or char_length(btrim(e.value #>> '{}')) not between 1 and 200
  ) then raise exception 'INVALID_ACTIONS'; end if;
  if p_idempotency_key is null or char_length(p_idempotency_key) not between 8 and 128 then raise exception 'INVALID_IDEMPOTENCY_KEY'; end if;

  perform public.ensure_wallet(v_owner);
  select * into v_wallet from public.wallets where user_id = v_owner for update;
  select * into v_existing from public.character_asset_jobs
    where owner_id = v_owner and idempotency_key = p_idempotency_key;
  if found then
    return jsonb_build_object('ok', true, 'reused', true, 'job', to_jsonb(v_existing));
  end if;

  select * into v_pricing from public.character_asset_pricing where id = true for share;
  if not found or not v_pricing.enabled then
    return jsonb_build_object('ok', false, 'error', 'pricing_disabled');
  end if;

  if public.is_unlimited(v_owner) then
    v_hold := 0; v_price := 0; v_price_usd := 0;
  else
    v_hold := v_pricing.max_hold_credits;
    v_price := v_pricing.price_credits;
    v_price_usd := v_pricing.price_usd;
    if v_wallet.balance - v_wallet.held < v_hold then
      return jsonb_build_object('ok', false, 'error', 'insufficient_credits',
        'needed', v_hold, 'available', greatest(v_wallet.balance - v_wallet.held, 0));
    end if;
  end if;

  insert into public.character_asset_jobs(
    owner_id, idempotency_key, prompt, cells, actions, price_credits,
    max_hold_credits, price_usd, pricing_version
  ) values (
    v_owner, p_idempotency_key, btrim(p_prompt), p_cells, p_actions,
    v_price, v_hold, v_price_usd, v_pricing.version
  ) returning * into v_job;

  update public.wallets set held = held + v_hold, updated_at = now() where user_id = v_owner;
  insert into public.character_asset_holds(job_id, owner_id, amount)
    values (v_job.id, v_owner, v_hold);

  return jsonb_build_object('ok', true, 'reused', false, 'job', to_jsonb(v_job));
end;
$$;

create or replace function public.cancel_character_asset_job(p_job uuid)
returns jsonb
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare
  v_owner uuid := auth.uid();
  v_job public.character_asset_jobs;
begin
  if v_owner is null then raise exception 'AUTH_REQUIRED'; end if;
  select * into v_job from public.character_asset_jobs
    where id = p_job and owner_id = v_owner for update;
  if not found then raise exception 'JOB_NOT_FOUND'; end if;

  if v_job.status = 'queued' then
    update public.character_asset_jobs
      set status = 'cancelled', cancel_requested = true, completed_at = now(), updated_at = now()
      where id = p_job returning * into v_job;
    perform public._release_character_asset_hold(p_job, 'released');
  elsif v_job.status = 'running' then
    update public.character_asset_jobs
      set cancel_requested = true, updated_at = now()
      where id = p_job returning * into v_job;
  end if;
  return jsonb_build_object('ok', true, 'job', to_jsonb(v_job));
end;
$$;

create or replace function public.claim_character_asset_job(p_worker text, p_release text)
returns setof public.character_asset_jobs
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare v_job uuid;
  v_expired uuid;
begin
  if p_worker is null or char_length(p_worker) not between 1 and 128 then raise exception 'INVALID_WORKER'; end if;
  if p_release is null or char_length(p_release) not between 1 and 128 then raise exception 'INVALID_RELEASE'; end if;
  if not exists (
    select 1 from public.character_engine_release_policy p
    join public.character_engine_workers w on w.release = p_release and w.worker = p_worker
    where p.id = true and p.expected_release = p_release and w.updated_at > now() - interval '1 minute'
  ) then raise exception 'CHARACTER_ENGINE_DEPLOYMENT_BLOCKED'; end if;

  for v_expired in
    select id from public.character_asset_jobs
    where status = 'running' and lease_expires_at < now() and attempts >= max_attempts
    for update skip locked
  loop
    update public.character_asset_jobs
      set status = case when cancel_requested then 'cancelled' else 'failed' end,
          error_code = case when cancel_requested then 'CANCELLED' else 'LEASE_EXHAUSTED' end,
          completed_at = now(), worker = null, release = null,
          lease_expires_at = null, updated_at = now()
      where id = v_expired;
    perform public._release_character_asset_hold(v_expired, 'released');
  end loop;

  select id into v_job
  from public.character_asset_jobs
  where cancel_requested = false and attempts < max_attempts
    and (status = 'queued' or (status = 'running' and lease_expires_at < now()))
  order by created_at
  limit 1
  for update skip locked;
  if v_job is null then return; end if;

  return query
  update public.character_asset_jobs
    set status = 'running', attempts = attempts + 1, worker = p_worker, release = p_release,
        heartbeat_at = now(), lease_expires_at = now() + interval '2 minutes',
        started_at = coalesce(started_at, now()), updated_at = now()
    where id = v_job
    returning *;
end;
$$;

create or replace function public.heartbeat_character_asset_job(p_job uuid, p_worker text, p_release text)
returns jsonb
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare v_job public.character_asset_jobs;
begin
  update public.character_asset_jobs
    set heartbeat_at = now(), lease_expires_at = now() + interval '2 minutes', updated_at = now()
    where id = p_job and status = 'running' and worker = p_worker and release = p_release
      and lease_expires_at > now()
    returning * into v_job;
  if not found then raise exception 'CHARACTER_ASSET_LEASE_LOST'; end if;
  return jsonb_build_object('ok', true, 'cancel_requested', v_job.cancel_requested,
    'lease_expires_at', v_job.lease_expires_at);
end;
$$;

create or replace function public.complete_character_asset_job(
  p_job uuid, p_worker text, p_release text, p_object_path text,
  p_sha256 text, p_byte_size bigint, p_metadata jsonb,
  p_compute_ms bigint, p_cost_usd numeric
)
returns jsonb
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare
  v_job public.character_asset_jobs;
  v_hold public.character_asset_holds;
  v_charge numeric;
  v_ledger uuid;
  v_asset public.character_assets;
begin
  select * into v_job from public.character_asset_jobs
    where id = p_job and status = 'running' and worker = p_worker and release = p_release
      and lease_expires_at > now()
    for update;
  if not found then raise exception 'CHARACTER_ASSET_LEASE_LOST'; end if;
  if v_job.cancel_requested then
    update public.character_asset_jobs set status = 'cancelled', completed_at = now(), updated_at = now() where id = p_job;
    perform public._release_character_asset_hold(p_job, 'released');
    return jsonb_build_object('ok', false, 'error', 'cancelled');
  end if;
  if p_object_path is null or p_object_path <> (v_job.owner_id::text || '/' || v_job.id::text || '/character.bundle.json') then raise exception 'INVALID_ARTIFACT_PATH'; end if;
  if p_sha256 is null or p_sha256 !~ '^[0-9a-f]{64}$' then raise exception 'INVALID_ARTIFACT_HASH'; end if;
  if p_byte_size is null or p_byte_size not between 1 and 134217728 then raise exception 'INVALID_ARTIFACT_SIZE'; end if;
  if p_metadata is null or jsonb_typeof(p_metadata) <> 'object'
     or coalesce(p_metadata->>'format','') <> 'sailor.character-bundle'
     or coalesce(p_metadata->>'format_version','') <> '1' then raise exception 'INVALID_ARTIFACT_METADATA'; end if;
  if coalesce(p_compute_ms, -1) < 0 or coalesce(p_cost_usd, -1) < 0 then raise exception 'INVALID_COST'; end if;
  if not exists (select 1 from storage.objects where bucket_id = 'character-assets' and name = p_object_path) then
    raise exception 'ARTIFACT_NOT_UPLOADED';
  end if;

  select * into v_hold from public.character_asset_holds where job_id = p_job for update;
  if not found or v_hold.status <> 'held' then raise exception 'ASSET_HOLD_NOT_FOUND'; end if;
  v_charge := case when public.is_unlimited(v_job.owner_id) then 0 else v_job.price_credits end;
  if v_charge > v_hold.amount then raise exception 'ASSET_HOLD_TOO_SMALL'; end if;

  insert into public.credit_ledger(user_id, delta, kind, ref, cost_usd, price_usd, note)
  values (v_job.owner_id, -v_charge, 'character_asset', 'character-asset:' || v_job.id::text,
    p_cost_usd, case when v_charge = 0 then 0 else v_job.price_usd end, 'Sailor character asset generation')
  on conflict (ref) do nothing
  returning id into v_ledger;
  if v_ledger is null then raise exception 'ASSET_SETTLEMENT_ALREADY_EXISTS'; end if;

  update public.wallets
    set balance = balance - v_charge,
        held = greatest(held - v_hold.amount, 0),
        lifetime_spent = lifetime_spent + v_charge,
        updated_at = now()
    where user_id = v_job.owner_id;
  update public.character_asset_holds
    set status = 'settled', completed_at = now() where id = v_hold.id;
  insert into public.character_assets(owner_id, job_id, object_path, sha256, byte_size, schema_version, metadata)
  values (v_job.owner_id, v_job.id, p_object_path, p_sha256, p_byte_size, 1, p_metadata)
  returning * into v_asset;
  update public.character_asset_jobs
    set status = 'succeeded', progress = 100, artifact_path = p_object_path,
        artifact_sha256 = p_sha256, artifact_bytes = p_byte_size, artifact_metadata = p_metadata,
        compute_ms = p_compute_ms, cost_usd = p_cost_usd, settled_at = now(),
        completed_at = now(), updated_at = now()
    where id = p_job;
  return jsonb_build_object('ok', true, 'asset', to_jsonb(v_asset));
end;
$$;

create or replace function public.fail_character_asset_job(
  p_job uuid, p_worker text, p_release text, p_error_code text, p_compute_ms bigint
)
returns jsonb
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare
  v_job public.character_asset_jobs;
  v_terminal boolean;
begin
  select * into v_job from public.character_asset_jobs
    where id = p_job and status = 'running' and worker = p_worker and release = p_release
      and lease_expires_at > now()
    for update;
  if not found then raise exception 'CHARACTER_ASSET_LEASE_LOST'; end if;
  v_terminal := v_job.cancel_requested or v_job.attempts >= v_job.max_attempts;
  if v_terminal then
    update public.character_asset_jobs
      set status = case when cancel_requested then 'cancelled' else 'failed' end,
          error_code = left(coalesce(p_error_code, 'ENGINE_ERROR'), 64),
          compute_ms = greatest(coalesce(p_compute_ms, 0), 0),
          completed_at = now(), worker = null, release = null,
          lease_expires_at = null, updated_at = now()
      where id = p_job returning * into v_job;
    perform public._release_character_asset_hold(p_job, 'released');
  else
    update public.character_asset_jobs
      set status = 'queued', error_code = left(coalesce(p_error_code, 'ENGINE_RETRY'), 64),
          compute_ms = coalesce(compute_ms, 0) + greatest(coalesce(p_compute_ms, 0), 0),
          worker = null, release = null, heartbeat_at = null, lease_expires_at = null, updated_at = now()
      where id = p_job returning * into v_job;
  end if;
  return jsonb_build_object('ok', true, 'job', to_jsonb(v_job));
end;
$$;

revoke all on function public._release_character_asset_hold(uuid, text) from public, anon, authenticated;
revoke all on function public.create_character_asset_job(text, integer, jsonb, text) from public, anon;
revoke all on function public.cancel_character_asset_job(uuid) from public, anon;
revoke all on function public.claim_character_asset_job(text, text) from public, anon, authenticated;
revoke all on function public.heartbeat_character_asset_job(uuid, text, text) from public, anon, authenticated;
revoke all on function public.complete_character_asset_job(uuid, text, text, text, text, bigint, jsonb, bigint, numeric) from public, anon, authenticated;
revoke all on function public.fail_character_asset_job(uuid, text, text, text, bigint) from public, anon, authenticated;
grant execute on function public.create_character_asset_job(text, integer, jsonb, text) to authenticated;
grant execute on function public.cancel_character_asset_job(uuid) to authenticated;
grant execute on function public.claim_character_asset_job(text, text) to service_role;
grant execute on function public.heartbeat_character_asset_job(uuid, text, text) to service_role;
grant execute on function public.complete_character_asset_job(uuid, text, text, text, text, bigint, jsonb, bigint, numeric) to service_role;
grant execute on function public.fail_character_asset_job(uuid, text, text, text, bigint) to service_role;
