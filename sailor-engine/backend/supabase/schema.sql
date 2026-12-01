-- Sailor backend schema (accounts, saves, games, matches, assets, jobs, reports).
-- NOT APPLIED to any project. Review, then run through a migration on a branch or test project first.
-- Every table has row level security on; users only reach their own rows unless a policy says otherwise.

create table if not exists public.profiles (
  id uuid primary key references auth.users(id) on delete cascade,
  display_name text not null check (char_length(display_name) between 2 and 24),
  region text not null default 'eu',
  skill real not null default 1000,
  created_at timestamptz not null default now()
);

create table if not exists public.saves (
  id bigint generated always as identity primary key,
  user_id uuid not null references auth.users(id) on delete cascade,
  game_id uuid not null,
  slot smallint not null check (slot between 0 and 9),
  format_version int not null,
  data bytea not null check (octet_length(data) <= 1048576),
  updated_at timestamptz not null default now(),
  unique (user_id, game_id, slot)
);

create table if not exists public.games (
  id uuid primary key default gen_random_uuid(),
  owner_id uuid not null references auth.users(id) on delete cascade,
  title text not null check (char_length(title) between 1 and 80),
  description text not null,
  manifest_version int not null default 0,
  published boolean not null default false,
  created_at timestamptz not null default now()
);

create table if not exists public.assets (
  hash text primary key check (char_length(hash) = 64),
  size_bytes bigint not null check (size_bytes > 0),
  kind text not null,
  storage_path text not null,
  created_at timestamptz not null default now()
);

create table if not exists public.game_assets (
  game_id uuid not null references public.games(id) on delete cascade,
  name text not null,
  hash text not null references public.assets(hash),
  primary key (game_id, name)
);

create table if not exists public.matches (
  id uuid primary key default gen_random_uuid(),
  game_id uuid not null references public.games(id),
  room int not null,
  started_at timestamptz not null default now(),
  ended_at timestamptz
);
create table if not exists public.match_players (
  match_id uuid not null references public.matches(id) on delete cascade,
  user_id uuid not null references auth.users(id),
  result text check (result in ('win','loss','draw','left')),
  primary key (match_id, user_id)
);

create table if not exists public.jobs (
  id bigint generated always as identity primary key,
  user_id uuid not null references auth.users(id) on delete cascade,
  idempotency_key text not null,
  stage text not null default 'plan',
  status text not null default 'queued' check (status in ('queued','running','done','failed','halted')),
  budget_cents int not null check (budget_cents between 0 and 100000),
  spent_cents int not null default 0,
  attempt int not null default 0,
  revisions int not null default 0,
  ready_at timestamptz not null default now(),
  created_at timestamptz not null default now(),
  unique (user_id, idempotency_key)
);

create table if not exists public.reports (
  id bigint generated always as identity primary key,
  reporter_id uuid not null references auth.users(id),
  game_id uuid references public.games(id) on delete set null,
  reason text not null check (char_length(reason) <= 500),
  status text not null default 'open' check (status in ('open','actioned','dismissed')),
  created_at timestamptz not null default now()
);

create index if not exists saves_user on public.saves(user_id);
create index if not exists games_owner on public.games(owner_id);
create index if not exists jobs_ready on public.jobs(status, ready_at);
create index if not exists match_players_user on public.match_players(user_id);

alter table public.profiles enable row level security;
alter table public.saves enable row level security;
alter table public.games enable row level security;
alter table public.assets enable row level security;
alter table public.game_assets enable row level security;
alter table public.matches enable row level security;
alter table public.match_players enable row level security;
alter table public.jobs enable row level security;
alter table public.reports enable row level security;

create policy "own profile" on public.profiles for all using (id = (select auth.uid())) with check (id = (select auth.uid()));
create policy "read profiles of others" on public.profiles for select using (true);
create policy "own saves" on public.saves for all using (user_id = (select auth.uid())) with check (user_id = (select auth.uid()));
create policy "own games" on public.games for all using (owner_id = (select auth.uid())) with check (owner_id = (select auth.uid()));
create policy "read published games" on public.games for select using (published);
create policy "read assets" on public.assets for select using (true);
create policy "read game assets of visible games" on public.game_assets for select
  using (exists (select 1 from public.games g where g.id = game_id and (g.published or g.owner_id = (select auth.uid()))));
create policy "own match rows" on public.match_players for select using (user_id = (select auth.uid()));
create policy "read my matches" on public.matches for select
  using (exists (select 1 from public.match_players p where p.match_id = id and p.user_id = (select auth.uid())));
create policy "own jobs read" on public.jobs for select using (user_id = (select auth.uid()));
create policy "own jobs create" on public.jobs for insert with check (user_id = (select auth.uid()) and spent_cents = 0 and status = 'queued');
create policy "file a report" on public.reports for insert with check (reporter_id = (select auth.uid()));
create policy "see own reports" on public.reports for select using (reporter_id = (select auth.uid()));
-- Writes to assets, matches, match_players and job progress are done only by trusted server code with the service role.
