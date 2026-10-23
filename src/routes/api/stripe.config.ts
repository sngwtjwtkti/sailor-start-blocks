import { createFileRoute } from "@tanstack/react-router";

// Publishable Stripe key for the in-app checkout sheet. Publishable keys are safe to expose;
// when the secret is not configured the app falls back to hosted checkout.
export const Route = createFileRoute("/api/stripe/config")({
  server: {
    handlers: {
      GET: async () => {
        const key = process.env["STRIPE_PUBLISHABLE_KEY"] ?? null;
        return Response.json({ key }, { headers: { "cache-control": "no-store" } });
      },
    },
  },
});
