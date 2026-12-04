-- Applied to production. Stores the app URL and shared secret in a private table (the hosted database does not allow `alter database set`).
-- After applying elsewhere, insert the two rows: notify_url and notify_secret (same value as the NOTIFY_SECRET env var).
create table if not exists public.app_private_config (key text primary key, value text not null);
alter table public.app_private_config enable row level security;
revoke all on public.app_private_config from public, anon, authenticated;
grant all on public.app_private_config to service_role;

create or replace function public.notify_event(_user uuid, _event text, _game uuid, _title text, _body text, _url text)
returns void language plpgsql security definer set search_path = public as $$
declare _u text; _s text;
begin
  select value into _u from public.app_private_config where key = 'notify_url';
  select value into _s from public.app_private_config where key = 'notify_secret';
  if _u is null or _u = '' or _s is null or _s = '' or _user is null then return; end if;
  perform net.http_post(url := _u, headers := jsonb_build_object('content-type','application/json','x-notify-secret',_s),
    body := jsonb_build_object('user_id',_user,'event',_event,'game_id',_game,'title',_title,'body',_body,'url',_url));
exception when others then null;
end $$;
revoke all on function public.notify_event(uuid,text,uuid,text,text,text) from public, anon, authenticated;
revoke all on function public.trg_notify_game_status(), public.trg_notify_build_paused(), public.trg_notify_wallet(), public.trg_notify_ledger(), public.trg_notify_player() from public, anon, authenticated;
