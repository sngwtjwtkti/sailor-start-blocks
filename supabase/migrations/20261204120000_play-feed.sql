-- Play feed: public games that anyone signed in can browse.
-- NOT applied automatically. Review, then apply from the Supabase SQL editor or CLI.
create or replace function public.list_public_games(_limit integer default 30)
returns jsonb
language sql
stable
security definer
set search_path = public
as $$
  select coalesce(jsonb_agg(row_to_json(t)), '[]'::jsonb)
  from (
    select g.id, g.title, g.slug, left(coalesce(g.prompt, ''), 300) as prompt, g.created_at
    from public.games g
    where g.is_public = true and g.slug is not null
    order by g.created_at desc
    limit least(greatest(coalesce(_limit, 30), 1), 60)
  ) t;
$$;
revoke all on function public.list_public_games(integer) from public;
grant execute on function public.list_public_games(integer) to anon, authenticated;
