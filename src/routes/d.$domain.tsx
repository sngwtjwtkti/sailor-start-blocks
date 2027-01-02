import { createFileRoute } from "@tanstack/react-router";

// Internal target for creator-owned domains, reached through the sailor.games forwarder.
// Only games whose custom domain is verified active are served.
export const Route = createFileRoute("/d/$domain")({
  head: () => ({ meta: [
    { title: "Play a creator’s game — Sailor" },
    { name: "description", content: "A published Sailor game on its creator’s own domain." },
    { property: "og:title", content: "Play a creator’s game — Sailor" },
    { property: "og:description", content: "A published Sailor game on its creator’s own domain." },
    { property: "og:type", content: "website" },
    { name: "twitter:card", content: "summary_large_image" },
  ] }),
  server: {
    handlers: {
      GET: async ({ params, request }) => {
        const { notFound, serveByHost } = await import("@/lib/serve-game.server");
        const d = params.domain.toLowerCase();
        if (d.length > 253 || !/^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/.test(d)) return notFound();
        return serveByHost(null, d, request);
      },
    },
  },
});
