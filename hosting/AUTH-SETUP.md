# External Supabase signup codes

Resend is linked. `sailor.build` is registered with Resend; its DNS sender verification is pending. No test emails have been sent.

1. Verify the DNS records shown for sailor.build in the Resend Domains dashboard. These are email records, separate from Lovable website records. Keep existing email records.
2. Publish the app so the signed endpoint is available: `https://project--6a04c915-adcf-4931-b814-a2ca39ea85b0.lovable.app/api/public/auth-email`.
3. In Supabase Authentication → Hooks, add a Send Email HTTP hook pointing to that endpoint. The matching `SAILOR_AUTH_EMAIL_HOOK_SECRET` has been saved securely in Lovable. Do not enable the hook before the endpoint and Resend sender are ready.
4. Authentication → Providers → Email: keep email confirmation enabled and set Email OTP Length to 6. Authentication → Email Templates → Confirm signup: use `{{ .Token }}` instead of the confirmation link, including for the fallback sender before the hook is enabled.
5. Authentication → URL Configuration: allow `https://sailor.build/` and the exact preview origin. The existing Google sign-in call is unchanged; the latest hosted public-settings check confirms Google and Email enabled, signup allowed and email confirmation required.
6. Enable the Send Email hook, create a new account with a password, enter the inbox PIN, sign out, and sign back in with the password. Check wrong/expired-code errors and resend.

The hook verifies Standard Webhooks signatures before sending. It sends Supabase-issued codes, never fabricated PINs or sign-in links. It uses Resend idempotency per signed event and does not log codes, recipients or signatures. Resend/email delivery and storage may incur normal provider costs; there are no image-generation calls.