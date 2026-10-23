-- Owner-only game deletion. Security definer so one atomic call removes the game and
-- everything that belongs to it; the owner check happens inside, never in client code.
create or replace function public.delete_game(_game uuid)
returns jsonb
language plpgsql
security definer
set search_path = public
as $$
declare
  _owner uuid;
begin
  select owner_id into _owner from public.games where id = _game;
  if _owner is null then
    return jsonb_build_object('ok', false, 'reason', 'NOT_FOUND');
  end if;
  if auth.uid() is distinct from _owner then
    return jsonb_build_object('ok', false, 'reason', 'NOT_OWNER');
  end if;

  -- Children first, in dependency order.
  delete from public.meter_holds where build_id in (select id from public.builds where game_id = _game);
  delete from public.build_events where build_id in (select id from public.builds where game_id = _game);
  delete from public.admin_diagnostics where build_id in (select id from public.builds where game_id = _game);
  delete from public.builds where game_id = _game;
  delete from public.messages where game_id = _game;
  delete from public.game_versions where game_id = _game;
  delete from public.game_scores where game_id = _game;
  delete from public.game_saves where game_id = _game;
  delete from public.game_players where game_id = _game;
  delete from public.push_subscriptions where game_id = _game;
  delete from public.push_broadcasts where game_id = _game;
  delete from public.android_apps where game_id = _game;
  delete from public.games where id = _game;

  return jsonb_build_object('ok', true);
end;
$$;

revoke all on function public.delete_game(uuid) from public;
revoke all on function public.delete_game(uuid) from anon;
grant execute on function public.delete_game(uuid) to authenticated;