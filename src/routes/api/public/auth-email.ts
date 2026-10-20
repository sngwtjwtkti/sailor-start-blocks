import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/api/public/auth-email')({
  server: { handlers: {
    POST: async ({ request }) => {
      const { deliverAuthEmail } = await import('@/lib/auth-email.server');
      return deliverAuthEmail(request,{
        secret:process.env['SUPABASE_AUTH_EMAIL_HOOK_SECRET'],
        apiKey:process.env['LOVABLE_API_KEY'],
        connectionKey:process.env['RESEND_API_KEY'],
        gatewayBase:process.env['CONNECTOR_GATEWAY_BASE_URL'],
      });
    },
  } },
});