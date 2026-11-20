// Separately deployed Cloudflare Worker Route, not a wildcard Custom Domain.
export default {
  async fetch(request, env) {
    const incoming = new URL(request.url), root = env.GAME_ROOT || 'sailor.games';
    if (incoming.hostname === root || incoming.hostname === 'www.' + root) return Response.redirect('https://sailor.build/', 301);
    const host = incoming.hostname.toLowerCase();
    // Creator-owned domains arrive here through Cloudflare custom hostnames (fallback origin domains.<root>).
    const custom = !host.endsWith('.' + root);
    const slug = custom ? '' : host.slice(0, -root.length - 1);
    if (custom ? !/^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/.test(host) : (!/^[a-z0-9]([a-z0-9-]{1,38}[a-z0-9])$/.test(slug) || ['www','api','app','play','admin','domains','mail'].includes(slug))) return new Response('Unknown game address', { status:404 });
    if (custom && incoming.pathname === '/.well-known/assetlinks.json') return new Response('Not found', { status:404 });
    const push = incoming.pathname === '/api/public/push/subscribe';
    const gx = /^\/gx\/[A-Za-z0-9-]+\/[A-Za-z0-9.\/-]+$/.test(incoming.pathname) && !incoming.pathname.includes('..');
    const links = incoming.pathname === '/.well-known/assetlinks.json', adstxt = incoming.pathname === '/ads.txt';
    if (!links && !adstxt && !gx && !['/','/sw.js','/favicon.ico','/api/public/push/subscribe'].includes(incoming.pathname)) return new Response('Not found', { status:404 });
    if (!(push ? request.method === 'POST' : ['GET','HEAD'].includes(request.method))) return new Response('Method not allowed', { status:405 });
    const destination = new URL(incoming.pathname === '/' ? (custom ? '/d/' + host : '/g/' + slug) : links ? '/api/public/assetlinks/' + slug : adstxt ? '/ads.txt' : incoming.pathname, env.APP_ORIGIN || 'https://sailor.build');
    destination.search = adstxt ? '?game=' + encodeURIComponent(custom ? host : slug) : incoming.search;
    const headers = new Headers(request.headers);
    ['host','x-forwarded-host','cookie','authorization','origin','referer'].forEach(k => headers.delete(k));
    const upstream = await fetch(destination, { method:request.method, headers, body:['GET','HEAD'].includes(request.method) ? undefined : request.body, redirect:'manual' });
    if (upstream.status >= 300 && upstream.status < 400) return new Response('Game hosting configuration needs attention', { status:502 });
    const response = new Response(upstream.body, upstream);
    if (!gx) response.headers.set('cache-control', links || adstxt ? 'public, max-age=300' : 'no-store'); response.headers.delete('set-cookie');
    return response;
  },
};