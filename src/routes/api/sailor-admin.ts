import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/api/sailor-admin')({
  server: { handlers: {
    GET: async ({ request }) => {
      const { handleAdminRequest } = await import('@/lib/sailor-admin.server');
      return handleAdminRequest(request);
    },
    POST: async ({ request }) => {
      const { handleAdminRequest } = await import('@/lib/sailor-admin.server');
      return handleAdminRequest(request);
    },
  } },
});