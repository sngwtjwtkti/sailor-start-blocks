import { createFileRoute } from "@tanstack/react-router";

// Publishable Stripe key for the in-app checkout sheet. Publishable keys are safe to expose;
// when the secret is not configured the app falls back to hosted checkout.
// Live publishable key (safe to ship in client code).
const PUBLISHABLE_KEY = "pk_live_51U4oTkR2zq1zhoVaGe5puz1IOHtvs547DE985B1lCmIWm4UrAY3S7u1WCaDWAC2J3KBEnu5Oyv3Pr6kMkuOx3DUV00vhJdIemq";

export const Route = createFileRoute("/api/stripe/config")({
  server: {
    handlers: {
      GET: async () => {
        const key = process.env["STRIPE_PUBLISHABLE_KEY"] ?? PUBLISHABLE_KEY;
        return Response.json({ key }, { headers: { "cache-control": "no-store" } });
      },
    },
  },
});
