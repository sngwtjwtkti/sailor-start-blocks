// Separately deployed Cloudflare Worker Route, not a wildcard Custom Domain.
export default {
  async fetch(request, env) {
    const incoming = new URL(request.url), root = env.GAME_ROOT || 'sailor.games';
    if (!incoming.hostname.endsWith('.' + root)) return new Response('Unknown game address', { status:404 });
    const slug = incoming.hostname.slice(0, -root.length - 1).toLowerCase();
    if (!/^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$/.test(slug) || ['www','api','app','play','admin','domains','mail'].includes(slug)) return new Response('Unknown game address', { status:404 });
    const destination = new URL(incoming.pathname === '/' ? '/g/' + slug : incoming.pathname, env.APP_ORIGIN || 'https://sailor.games');
    destination.search = incoming.search;
    const headers = new Headers(request.headers);
    ['host','x-forwarded-host','cookie','authorization'].forEach(k => headers.delete(k));
    const upstream = await fetch(destination, { method:request.method, headers, body:['GET','HEAD'].includes(request.method) ? undefined : request.body, redirect:'manual' });
    if (upstream.status >= 300 && upstream.status < 400) return new Response('Game hosting configuration needs attention', { status:502 });
    const response = new Response(upstream.body, upstream);
    response.headers.set('cache-control','no-store'); response.headers.delete('set-cookie');
    return response;
  },
};