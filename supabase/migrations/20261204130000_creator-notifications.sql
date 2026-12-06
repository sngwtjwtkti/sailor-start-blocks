-- Creator notifications over free Web Push (VAPID). NOT applied automatically: review, then apply.
-- After applying, set two database settings so triggers can reach the app (replace values):
--   alter database postgres set app.notify_url    = 'https://YOUR-APP-DOMAIN/api/public/notify/event';
--   alter database postgres set app.notify_secret = 'LONG-RANDOM-STRING';   -- also set NOTIFY_SECRET in the app's env
-- Requires the pg_net extension (free on Supabase): create extension if not exists pg_net;

alter table public.profiles add column if not exists notif_prefs jsonb not null default '{}'::jsonb;

create table if not exists public.user_push_subscriptions (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  endpoint text not null,
  p256dh text not null,
  auth text not null,
  user_agent text,
  created_at timestamptz not null default now(),
  unique (user_id, endpoint)
);
alter table public.user_push_subscriptions enable row level security;
grant all on public.user_push_subscriptions to service_role;
grant select, delete on public.user_push_subscriptions to authenticated;
create policy "Users see their own devices" on public.user_push_subscriptions for select to authenticated using (auth.uid() = user_id);
create policy "Users remove their own devices" on public.user_push_subscriptions for delete to authenticated using (auth.uid() = user_id);

create extension if not exists pg_net;

-- Fire-and-forget call to the app. Never blocks or fails the write that triggered it.
create or replace function public.notify_event(_user uuid, _event text, _game uuid, _title text, _body text, _url text)
returns void language plpgsql security definer set search_path = public as $$
declare _u text := current_setting('app.notify_url', true); _s text := current_setting('app.notify_secret', true);
begin
  if _u is null or _u = '' or _s is null or _s = '' or _user is null then return; end if;
  perform net.http_post(url := _u, headers := jsonb_build_object('content-type','application/json','x-notify-secret',_s),
    body := jsonb_build_object('user_id',_user,'event',_event,'game_id',_game,'title',_title,'body',_body,'url',_url));
exception when others then null;
end $$;
revoke all on function public.notify_event(uuid,text,uuid,text,text,text) from public, anon, authenticated;

create or replace function public.trg_notify_game_status() returns trigger language plpgsql security definer set search_path = public as $$
begin
  if old.status is distinct from new.status then
    if new.status = 'ready' and old.status = 'building' then
      perform public.notify_event(new.owner_id,'build_ready',new.id,'"'||coalesce(new.title,'Your game')||'" is ready','It passed its tests. Tap to play.','/#/chat/'||new.id);
    elsif new.status = 'failed' then
      perform public.notify_event(new.owner_id,'build_failed',new.id,'"'||coalesce(new.title,'Your game')||'" needs a retry','Tap to see what happened and try again.','/#/chat/'||new.id);
    end if;
  end if;
  return new;
end $$;
drop trigger if exists notify_game_status on public.games;
create trigger notify_game_status after update of status on public.games for each row execute function public.trg_notify_game_status();

create or replace function public.trg_notify_build_paused() returns trigger language plpgsql security definer set search_path = public as $$
begin
  if new.status = 'paused' and old.status is distinct from 'paused' then
    perform public.notify_event(new.owner_id,'build_paused',new.game_id,'Sailor paused your game','Your progress is saved. Open Sailor to continue.','/#/chat/'||new.game_id);
  end if;
  return new;
end $$;
drop trigger if exists notify_build_paused on public.builds;
create trigger notify_build_paused after update of status on public.builds for each row execute function public.trg_notify_build_paused();

create or replace function public.trg_notify_wallet() returns trigger language plpgsql security definer set search_path = public as $$
begin
  if (old.balance - old.held) >= 10 and (new.balance - new.held) < 10 then
    perform public.notify_event(new.user_id,'credits_low',null,'You are running low on credits','Top up so your next build is not interrupted.','/#/credits');
  end if;
  return new;
end $$;
drop trigger if exists notify_wallet on public.wallets;
create trigger notify_wallet after update of balance, held on public.wallets for each row execute function public.trg_notify_wallet();

create or replace function public.trg_notify_ledger() returns trigger language plpgsql security definer set search_path = public as $$
begin
  if new.kind = 'purchase' and new.delta > 0 then
    perform public.notify_event(new.user_id,'purchase',null,'Credits added','Your purchase went through. Happy building.','/#/credits');
  end if;
  return new;
end $$;
drop trigger if exists notify_ledger on public.credit_ledger;
create trigger notify_ledger after insert on public.credit_ledger for each row execute function public.trg_notify_ledger();

create or replace function public.trg_notify_player() returns trigger language plpgsql security definer set search_path = public as $$
declare _n bigint; _o uuid; _t text;
begin
  select count(*) into _n from public.game_players where game_id = new.game_id;
  if _n in (1,10,100,1000,10000,100000) then
    select owner_id, title into _o, _t from public.games where id = new.game_id;
    perform public.notify_event(_o, case when _n = 1 then 'first_player' else 'player_milestone' end, new.game_id,
      case when _n = 1 then 'Your first player!' else _n||' players on "'||coalesce(_t,'your game')||'"' end,
      case when _n = 1 then '"'||coalesce(_t,'Your game')||'" just got its first player.' else 'Nice. Open Studio to see how it is growing.' end, '/#/studio');
  end if;
  return new;
end $$;
drop trigger if exists notify_player on public.game_players;
create trigger notify_player after insert on public.game_players for each row execute function public.trg_notify_player();

-- Android app (FCM) device tokens
create table if not exists public.user_fcm_tokens (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references auth.users(id) on delete cascade,
  token text not null unique,
  created_at timestamptz not null default now()
);
alter table public.user_fcm_tokens enable row level security;
grant all on public.user_fcm_tokens to service_role;
grant select, delete on public.user_fcm_tokens to authenticated;
create policy "Users see their own app devices" on public.user_fcm_tokens for select to authenticated using (auth.uid() = user_id);
create policy "Users remove their own app devices" on public.user_fcm_tokens for delete to authenticated using (auth.uid() = user_id);
