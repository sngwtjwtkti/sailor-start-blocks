import { createFileRoute } from "@tanstack/react-router";

// Short, readable game address that works before a root domain is set up: /g/chef-escape
export const Route = createFileRoute("/g/$slug")({
  head: () => ({ meta: [
    { title: 'Discover a creator’s game — Sailor' },
    { name: 'description', content: 'Jump into a published Sailor creator game. No download required.' },
    { property: 'og:title', content: 'Discover a creator’s game — Sailor' },
    { property: 'og:description', content: 'Jump into a published Sailor creator game. No download required.' },
    { property: 'og:type', content: 'website' },
    { name: 'twitter:card', content: 'summary_large_image' },
  ] }),
  server: {
    handlers: {
      GET: async ({ params, request }) => {
        const { notFound, serveByHost } = await import("@/lib/serve-game.server");
        if (!/^[a-z0-9-]{3,40}$/i.test(params.slug)) return notFound();
        return serveByHost(params.slug, null, request);
      },
    },
  },
});
