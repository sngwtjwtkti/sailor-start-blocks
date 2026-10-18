import { createFileRoute } from "@tanstack/react-router";

// Short, readable game address that works before a root domain is set up: /g/chef-escape
export const Route = createFileRoute("/g/$slug")({
  server: {
    handlers: {
      GET: async ({ params }) => {
        const { notFound, serveByHost } = await import("@/lib/serve-game.server");
        if (!/^[a-z0-9-]{3,40}$/i.test(params.slug)) return notFound();
        return serveByHost(params.slug, null);
      },
    },
  },
});
