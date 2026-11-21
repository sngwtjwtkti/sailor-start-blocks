import { createFileRoute } from '@tanstack/react-router';
import { godotShell, parseManifest } from '@/lib/godot-shell';

// Signed URLs grant access only to the owner's selected version pack, never a session token.
export const Route = createFileRoute('/api/creator/preview')({ server: { handlers: { POST: async ({ request }) => {
  const token = request.headers.get('authorization')?.match(/^Bearer (.+)$/i)?.[1];
  if (!token) return Response.json({ error: 'Please sign in.' }, { status: 401 });
  const { supabaseAdmin } = await import('@/integrations/supabase/client.server');
  const { data: auth, error: authError } = await supabaseAdmin.auth.getUser(token);
  if (authError || !auth.user) return Response.json({ error: 'Please sign in again.' }, { status: 401 });
  let body: { game?: unknown; version?: unknown };
  try { const text = await request.text(); if (text.length > 512) throw new Error(); body = JSON.parse(text); }
  catch { return Response.json({ error: 'Invalid preview request.' }, { status: 400 }); }
  if (typeof body.game !== 'string' || !/^[0-9a-f-]{36}$/i.test(body.game) || typeof body.version !== 'number' || !Number.isSafeInteger(body.version) || body.version < 1) return Response.json({ error: 'Invalid preview request.' }, { status: 400 });
  const { data: game } = await supabaseAdmin.from('games').select('id').eq('id', body.game).eq('owner_id', auth.user.id).maybeSingle();
  if (!game) return Response.json({ error: 'Game not found in your account.' }, { status: 404 });
  const { data: version } = await supabaseAdmin.from('game_versions').select('bundle_path').eq('game_id', game.id).eq('version', body.version).maybeSingle();
  if (!version?.bundle_path?.endsWith('/godot.json')) return Response.json({ error: 'Godot version not found.' }, { status: 404 });
  const store = supabaseAdmin.storage.from('game-builds');
  const { data: file } = await store.download(version.bundle_path);
  const manifest = file ? parseManifest(await file.text()) : null;
  const prefix = version.bundle_path.replace(/godot\.json$/, '');
  if (!manifest || manifest.pck !== prefix + 'index.pck') return Response.json({ error: 'Invalid game pack.' }, { status: 409 });
  const { data: signed, error } = await store.createSignedUrl(manifest.pck, 3600);
  if (error || !signed) return Response.json({ error: 'Could not open game pack.' }, { status: 503 });
  const executable = new URL(`/gx/engine/${manifest.engine}/index`, request.url).href;
  return Response.json({ html: godotShell(game.id, version.bundle_path, manifest, { executable, pck: signed.signedUrl }) }, { headers: { 'cache-control': 'no-store' } });
} } } });