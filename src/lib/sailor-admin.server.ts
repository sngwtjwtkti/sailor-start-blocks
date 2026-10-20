import { createClient } from '@supabase/supabase-js';
import { canAccessOwnerConsole, redactBuildLogs } from './admin-access';

export async function handleAdminRequest(request: Request): Promise<Response> {
  const headers = { 'cache-control': 'no-store' };
  const reply = (data: unknown, status = 200) => Response.json(data, { status, headers });
  const token = request.headers.get('authorization')?.match(/^Bearer (.+)$/i)?.[1];
  if (!token) return reply({ error: 'Please sign in.' }, 401);
  const url = process.env['SUPABASE_URL'];
  const key = process.env['SUPABASE_PUBLISHABLE_KEY'] || process.env['SUPABASE_ANON_KEY'];
  if (!url || !key) return reply({ error: 'Admin access is unavailable.' }, 503);
  const client = createClient(url, key, {
    auth: { persistSession: false, autoRefreshToken: false },
    global: { headers: { apikey: key, Authorization: `Bearer ${token}` } },
  });
  const { data: auth, error: authError } = await client.auth.getUser(token);
  if (authError || !auth.user) return reply({ error: 'Please sign in again.' }, 401);
  const { data: owner, error: roleError } = await client.rpc('is_sailor_owner');
  if (roleError || !canAccessOwnerConsole(auth.user.id, owner === true)) return reply({ error: 'Sailor owner access required.' }, 403);
  if (new URL(request.url).searchParams.get('section') === 'legal') {
    const { handleLegalOwnerRequest } = await import('./legal-documents.server');
    return handleLegalOwnerRequest(request,client);
  }
  const { supabaseAdmin } = await import('@/integrations/supabase/client.server');
  if (request.method === 'POST') {
    if (Number(request.headers.get('content-length') || 0) > 64000) return reply({ error: 'Logs are too large.' }, 413);
    const text = await request.text();
    if (text.length > 64000) return reply({ error: 'Logs are too large.' }, 413);
    let input: { logs?: unknown; buildId?: unknown };
    try { input = JSON.parse(text); } catch { return reply({ error: 'Invalid submission.' }, 400); }
    if (typeof input.logs !== 'string' || !input.logs.trim() || input.logs.length > 50000) return reply({ error: 'Submit up to 50,000 characters of logs.' }, 400);
    const buildId = typeof input.buildId === 'string' && input.buildId ? input.buildId : null;
    if (buildId && !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(buildId)) return reply({ error: 'Invalid build reference.' }, 400);
    // Gateway deliberately disabled in this workspace. Never spend or silently use another provider.
    const { data, error } = await supabaseAdmin.from('admin_diagnostics').insert({
      owner_id: auth.user.id, build_id: buildId, logs: redactBuildLogs(input.logs), status: 'awaiting_gateway',
    }).select('id,status').single();
    if (error) return reply({ error: 'Could not save the logs.' }, 500);
    return reply({ submission: data, unavailable: true, message: 'Logs saved. A workspace admin must enable Lovable AI Gateway before diagnosis can run.' });
  }
  const [builds, accounts, ledger, diagnostics, economics, gameCount, userCount, buildCount, walletCount, running, failed] = await Promise.all([
    supabaseAdmin.from('builds').select('id,game_id,owner_id,status,error,attempts,worker,created_at,started_at,finished_at,credits_spent,cost_usd,qa_report').order('created_at', { ascending: false }).limit(100),
    supabaseAdmin.from('profiles').select('id,display_name,plan,created_at').order('created_at', { ascending: false }).limit(100),
    supabaseAdmin.from('credit_ledger').select('id,user_id,kind,delta,cost_usd,price_usd,created_at,note').order('created_at', { ascending: false }).limit(100),
    supabaseAdmin.from('admin_diagnostics').select('id,build_id,status,report,created_at').order('created_at', { ascending: false }).limit(30),
    supabaseAdmin.from('economics').select('credit_usd,markup,compute_usd_per_min').single(),
    supabaseAdmin.from('games').select('id', { count: 'exact', head: true }),
    supabaseAdmin.from('profiles').select('id', { count: 'exact', head: true }),
    supabaseAdmin.from('builds').select('id', { count: 'exact', head: true }),
    supabaseAdmin.from('wallets').select('user_id', { count: 'exact', head: true }),
    supabaseAdmin.from('builds').select('id', { count: 'exact', head: true }).eq('status', 'running'),
    supabaseAdmin.from('builds').select('id', { count: 'exact', head: true }).eq('status', 'failed'),
  ]);
  if ([builds,accounts,ledger,diagnostics,economics,gameCount,userCount,buildCount,walletCount,running,failed].some(r => r.error)) return reply({ error: 'Could not load admin records.' }, 503);
  return reply({ owner: true, gatewayEnabled: false, builds: builds.data, accounts: accounts.data, ledger: ledger.data, diagnostics: diagnostics.data, economics: economics.data,
    counts: { games: gameCount.count, accounts: userCount.count, builds: buildCount.count, wallets: walletCount.count, running: running.count, failed: failed.count } });
}