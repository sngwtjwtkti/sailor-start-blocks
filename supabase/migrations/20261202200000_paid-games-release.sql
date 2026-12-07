-- Paid games: a creator can put a one-time price on a whole game. Buyers get an access key that the game server checks.
-- Creators cannot write price_cents directly (column-level grants); they go through store_set_price.
alter table public.games add column if not exists price_cents integer check (price_cents is null or price_cents between 99 and 2999);

create table if not exists public.game_purchases (
  id uuid primary key default gen_random_uuid(),
  game_id uuid not null references public.games(id) on delete cascade,
  buyer uuid not null references auth.users(id) on delete cascade,
  amount_cents integer not null check (amount_cents >= 0),
  creator_cents integer not null default 0 check (creator_cents >= 0),
  stripe_session text not null unique,
  access_key text not null default replace(gen_random_uuid()::text || gen_random_uuid()::text, '-', ''),
  created_at timestamptz not null default now(),
  unique (game_id, buyer)
);
alter table public.game_purchases enable row level security;
revoke all on public.game_purchases from anon, authenticated;
grant select (id, game_id, buyer, amount_cents, created_at) on public.game_purchases to authenticated;
grant all on public.game_purchases to service_role;
drop policy if exists "buyers read own purchases" on public.game_purchases;
create policy "buyers read own purchases" on public.game_purchases for select to authenticated using (buyer = auth.uid());

create or replace function public.store_set_price(_game uuid, _cents integer)
returns integer language plpgsql security definer set search_path = public as $$
declare v integer := nullif(coalesce(_cents, 0), 0);
begin
  if auth.uid() is null then raise exception 'Please sign in'; end if;
  if v is not null and (v < 99 or v > 2999) then raise exception 'Price must be between $0.99 and $29.99'; end if;
  update public.games set price_cents = v where id = _game and owner_id = auth.uid();
  if not found then raise exception 'Game not found'; end if;
  return v;
end $$;
revoke all on function public.store_set_price(uuid, integer) from public, anon;
grant execute on function public.store_set_price(uuid, integer) to authenticated;
