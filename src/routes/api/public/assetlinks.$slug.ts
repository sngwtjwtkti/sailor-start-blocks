import { createFileRoute } from "@tanstack/react-router";

// Public by design: returns only the package name and signing fingerprints of a public game's Android app.
export const Route = createFileRoute("/api/public/assetlinks/$slug")({
  server: {
    handlers: {
      GET: async ({ params }) => {
        const { assetLinksResponse } = await import("@/lib/assetlinks.server");
        if (!/^[a-z0-9-]{3,40}$/i.test(params.slug)) return assetLinksResponse(null, null);
        return assetLinksResponse(params.slug, null);
      },
    },
  },
});
