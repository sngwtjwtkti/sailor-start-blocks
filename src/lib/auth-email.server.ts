import { Webhook } from 'standardwebhooks';
import { z } from 'zod';

const payloadSchema = z.object({
  user: z.object({ id: z.string().uuid(), email: z.string().email().max(320), new_email: z.union([z.string().email().max(320),z.literal('')]).nullish() }),
  email_data: z.object({
    email_action_type: z.enum(['signup', 'recovery', 'invite', 'magiclink', 'email_change', 'reauthentication']),
    token: z.string().regex(/^\d{6,10}$/),
    token_new: z.union([z.string().regex(/^\d{6,10}$/),z.literal('')]).nullish(),
  }),
});

export function verifiedAuthEmail(body: string, headers: Record<string,string>, secret: string) {
  return payloadSchema.parse(new Webhook(secret.replace(/^v1,/, '')).verify(body, headers));
}

export function authCodeMessages(payload: z.infer<typeof payloadSchema>) {
  const action = payload.email_data.email_action_type;
  if (action === 'signup' && !/^\d{6}$/.test(payload.email_data.token)) throw new Error('Configure signup OTP length to six digits');
  const subjects = { signup:'Verify your Sailor email', recovery:'Your Sailor password reset code', invite:'Your Sailor invitation code', magiclink:'Your Sailor verification code', email_change:'Confirm your Sailor email change', reauthentication:'Confirm your Sailor account' };
  const message = (to: string, code: string) => ({
    to: [to], subject: subjects[action],
    text: `Sailor\n\nYour verification code is:\n\n${code}\n\nEnter this code in Sailor. Do not share it with anyone.\n\nIf you did not request this, you can ignore this email.`,
  });
  if (action === 'email_change' && payload.user.new_email && payload.email_data.token_new) {
    return [message(payload.user.email,payload.email_data.token),message(payload.user.new_email,payload.email_data.token_new)];
  }
  return [message(action === 'email_change' ? payload.user.new_email ?? payload.user.email : payload.user.email,payload.email_data.token)];
}

export async function deliverAuthEmail(request: Request, config: {secret?: string | undefined; apiKey?: string | undefined; connectionKey?: string | undefined; gatewayBase?: string | undefined}, send = fetch) {
  if (!config.secret || !config.apiKey || !config.connectionKey) return Response.json({error:{http_code:503,message:'Email verification setup is incomplete'}},{status:503});
  const size = Number(request.headers.get('content-length') || 0);
  if (size > 65536) return new Response('Request too large',{status:413});
  const body = await request.text();
  if (body.length > 65536) return new Response('Request too large',{status:413});
  let payload;
  try {
    payload = verifiedAuthEmail(body,Object.fromEntries(request.headers),config.secret);
  } catch { return Response.json({error:{http_code:401,message:'Invalid email request'}},{status:401}); }
  let messages;
  try { messages=authCodeMessages(payload); }
  catch { return Response.json({error:{http_code:422,message:'Set email OTP length to six digits'}},{status:422}); }
  const gateway = (config.gatewayBase ?? 'https://connector-gateway.lovable.dev').replace(/\/$/,'');
  try {
    // At most two expected recipients, only for Supabase's secure dual-email-change flow.
    for (const [i,message] of messages.entries()) {
      const response = await send(`${gateway}/resend/emails`,{
        method:'POST',headers:{Authorization:`Bearer ${config.apiKey}`,'X-Connection-Api-Key':config.connectionKey,'Content-Type':'application/json','Idempotency-Key':`sailor-auth-${request.headers.get('webhook-id')}-${i}`},
        body:JSON.stringify({from:'Sailor <noreply@sailor.build>',...message}),
      });
      if (!response.ok) {
        // Never print provider bodies: they may echo the recipient or verification PIN.
        console.error('Sailor auth email provider rejected send',response.status);
        return Response.json({error:{http_code:502,message:'Verification email could not be sent'}},{status:502});
      }
    }
    return Response.json({});
  } catch { return Response.json({error:{http_code:502,message:'Verification email provider unavailable'}},{status:502}); }
}