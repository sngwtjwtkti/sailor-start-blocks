import { createFileRoute } from "@tanstack/react-router";

// Custom game domains are served by this app directly, so Android verifies them here.
export const Route = createFileRoute("/.well-known/assetlinks.json")({
  server: {
    handlers: {
      GET: async ({ request }) => {
        const { gameHost } = await import("@/lib/serve-game.server");
        const { assetLinksResponse } = await import("@/lib/assetlinks.server");
        const t = gameHost(request.headers.get("x-forwarded-host") ?? new URL(request.url).host);
        return assetLinksResponse(t?.slug ?? null, t?.domain ?? null);
      },
    },
  },
});
