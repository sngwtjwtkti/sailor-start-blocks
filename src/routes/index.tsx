import { createFileRoute } from "@tanstack/react-router";
import sailorHtml from "@/app/sailor.html?raw";

// The Sailor app is a self-contained page (its own styles, hash routing and
// Supabase client), served as-is at "/".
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
      GET: () =>
        new Response(sailorHtml, {
          headers: { "content-type": "text/html; charset=utf-8" },
        }),
    },
  },
  component: Index,
});

function Index() {
  if (typeof window !== "undefined") window.location.replace("/");
  return null;
}
