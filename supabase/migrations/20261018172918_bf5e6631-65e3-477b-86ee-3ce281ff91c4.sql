create table public.game_players (
  id uuid primary key default gen_random_uuid(),
  game_id uuid not null references public.games(id) on delete cascade,
  token_hash text not null,
  name text not null default 'Player',
  created_at timestamptz not null default now(),
  last_seen timestamptz not null default now()
);
create index on public.game_players(game_id);
create table public.game_saves (
  game_id uuid not null references public.games(id) on delete cascade,
  player_id uuid not null references public.game_players(id) on delete cascade,
  key text not null,
  value jsonb not null,
  updated_at timestamptz not null default now(),
  primary key (player_id, key)
);
create table public.game_scores (
  id uuid primary key default gen_random_uuid(),
  game_id uuid not null references public.games(id) on delete cascade,
  player_id uuid not null references public.game_players(id) on delete cascade,
  board text not null default 'main',
  score double precision not null,
  created_at timestamptz not null default now(),
  unique (player_id, board)
);
create index on public.game_scores(game_id, board, score desc);
grant all on public.game_players, public.game_saves, public.game_scores to service_role;
alter table public.game_players enable row level security;
alter table public.game_saves enable row level security;
alter table public.game_scores enable row level security;
create policy "Owners read players" on public.game_players for select to authenticated using (exists (select 1 from public.games g where g.id = game_id and g.owner_id = (select auth.uid())));
create policy "Owners read scores" on public.game_scores for select to authenticated using (exists (select 1 from public.games g where g.id = game_id and g.owner_id = (select auth.uid())));
grant select on public.game_players, public.game_scores to authenticated;

create or replace function public.kit_player(_game uuid, _player uuid, _token text)
returns boolean language sql stable security definer set search_path = public, extensions as $$
  select exists(select 1 from public.game_players where id=_player and game_id=_game and token_hash=encode(extensions.digest(_token,'sha256'),'hex'));
$$;
revoke execute on function public.kit_player(uuid,uuid,text) from public, anon, authenticated;

create or replace function public.kit_join(_game uuid, _name text default null)
returns jsonb language plpgsql security definer set search_path = public, extensions as $$
declare t text := encode(extensions.gen_random_bytes(24),'hex'); pid uuid;
begin
  if not exists(select 1 from public.games where id=_game and status='ready') then raise exception 'game not found'; end if;
  insert into public.game_players(game_id, token_hash, name)
  values (_game, encode(extensions.digest(t,'sha256'),'hex'), left(coalesce(nullif(trim(_name),''),'Player'),24))
  returning id into pid;
  return jsonb_build_object('player', pid, 'token', t);
end $$;

create or replace function public.kit_rename(_game uuid, _player uuid, _token text, _name text)
returns void language plpgsql security definer set search_path = public as $$
begin
  if not public.kit_player(_game,_player,_token) then raise exception 'bad player'; end if;
  update public.game_players set name=left(coalesce(nullif(trim(_name),''),'Player'),24), last_seen=now() where id=_player;
end $$;

create or replace function public.kit_set(_game uuid, _player uuid, _token text, _key text, _value jsonb)
returns void language plpgsql security definer set search_path = public as $$
begin
  if not public.kit_player(_game,_player,_token) then raise exception 'bad player'; end if;
  if length(_key) > 64 or pg_column_size(_value) > 65536 then raise exception 'too large'; end if;
  if (select count(*) from public.game_saves where player_id=_player and key<>_key) >= 50 then raise exception 'too many keys'; end if;
  insert into public.game_saves(game_id,player_id,key,value) values(_game,_player,_key,_value)
  on conflict (player_id,key) do update set value=excluded.value, updated_at=now();
end $$;

create or replace function public.kit_get(_game uuid, _player uuid, _token text, _key text)
returns jsonb language plpgsql stable security definer set search_path = public as $$
begin
  if not public.kit_player(_game,_player,_token) then raise exception 'bad player'; end if;
  return (select value from public.game_saves where player_id=_player and key=_key);
end $$;

create or replace function public.kit_score(_game uuid, _player uuid, _token text, _score double precision, _board text default 'main')
returns jsonb language plpgsql security definer set search_path = public as $$
declare b text := left(coalesce(_board,'main'),32); best double precision; r bigint;
begin
  if not public.kit_player(_game,_player,_token) then raise exception 'bad player'; end if;
  insert into public.game_scores(game_id,player_id,board,score) values(_game,_player,b,_score)
  on conflict (player_id,board) do update set score=greatest(public.game_scores.score, excluded.score), created_at=case when excluded.score>public.game_scores.score then now() else public.game_scores.created_at end
  returning score into best;
  select count(*)+1 into r from public.game_scores where game_id=_game and board=b and score>best;
  return jsonb_build_object('best',best,'rank',r);
end $$;

create or replace function public.kit_leaderboard(_game uuid, _board text default 'main', _limit int default 10)
returns table(name text, score double precision, player uuid) language sql stable security definer set search_path = public as $$
  select p.name, s.score, s.player_id from public.game_scores s join public.game_players p on p.id=s.player_id
  where s.game_id=_game and s.board=coalesce(_board,'main') order by s.score desc, s.created_at asc limit least(greatest(coalesce(_limit,10),1),100);
$$;

grant execute on function public.kit_join(uuid,text), public.kit_rename(uuid,uuid,text,text), public.kit_set(uuid,uuid,text,text,jsonb), public.kit_get(uuid,uuid,text,text), public.kit_score(uuid,uuid,text,double precision,text), public.kit_leaderboard(uuid,text,int) to anon, authenticated;