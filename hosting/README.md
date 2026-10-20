# Sailor wildcard game hosting

Lovable's connect flow rejects wildcard names. Connecting `sailor.games` alone does not host `*.sailor.games`.

This separate Cloudflare Worker Route maps `abc123.sailor.games/` internally to `https://sailor.games/g/abc123`. The root avoids the Lovable URL's primary-domain redirect. Game asset and push paths remain unchanged. Creator cookies and authorization are never forwarded.

## Setup still required
1. Add sailor.games to your Cloudflare account. Copy all website, verification and email records from GoDaddy before changing nameservers. Preserve Lovable's root routing and verification records.
2. Complete zone activation; create a proxied wildcard DNS record using the verified target from your origin setup, not an invented record. Confirm Universal SSL covers `*.sailor.games` and the root still works.
3. Deploy from this folder with `wrangler deploy`. This is separate from Railway and Lovable; Worker Custom Domains do not accept wildcards, so use the configured Route.
4. Open a real public game's hostname over HTTPS, test rename/reuse, `/sw.js` and `/api/public/push/subscribe`. Verify no redirect loops and root still serves the platform.
5. Only after passing these checks, set web-app server setting `SAILOR_GAME_DOMAINS_READY=true` and publish. Before then the UI reserves the game hostname and copies the working `/g/<slug>` link.

No Cloudflare credentials or zone delegation were available; this Worker is prepared but not deployed.