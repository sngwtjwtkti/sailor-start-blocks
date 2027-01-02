import { createFileRoute } from "@tanstack/react-router";
import sailorHtml from "@/app/sailor.html?raw";

// The Sailor app is a self-contained page (its own styles, hash routing and
// Supabase client), served as-is at "/". Requests arriving on a game's own
// address (slug.<root domain> or a connected custom domain) get that game instead.
export const Route = createFileRoute("/")({
  head: () => ({
    meta: [
      { title: "Sailor — Describe a game, play it in minutes" },
      { name: "description", content: "Sailor turns one sentence into a real, playable mobile game." },
      { property: "og:title", content: "Sailor — Describe a game, play it in minutes" },
      { property: "og:description", content: "Sailor turns one sentence into a real, playable mobile game." },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  server: {
    handlers: {
      GET: async ({ request }) => {
        const { gameHost, serveByHost } = await import("@/lib/serve-game.server");
        const host = request.headers.get("x-forwarded-host") ?? request.headers.get("host") ?? "";
        const target = gameHost(host);
        if (target) return serveByHost(target.slug, target.domain, request);
        // Inject PostHog analytics config into the static page.
        const phKey = process.env["POSTHOG_API_KEY"] ?? "";
        const phHost = (process.env["POSTHOG_REGION"] ?? "us") === "us" ? "https://us.i.posthog.com" : "https://eu.i.posthog.com";
        const html = sailorHtml
          .replace("__POSTHOG_KEY__", phKey)
          .replace("__POSTHOG_HOST__", phHost)
          .replace('"__GAME_DOMAINS_READY__"', process.env["SAILOR_GAME_DOMAINS_READY"] === "true" ? "true" : "false");
        return new Response(html, { headers: { "content-type": "text/html; charset=utf-8" } });
      },
    },
  },
  component: Index,
});

function Index() {
  if (typeof window !== "undefined") window.location.replace("/");
  return null;
}
