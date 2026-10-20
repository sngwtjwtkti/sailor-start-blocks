import { describe,it,expect,vi } from 'vitest';
import { Webhook } from 'standardwebhooks';
import { verifiedAuthEmail,authCodeMessages,deliverAuthEmail } from './auth-email.server';
const secret = 'whsec_' + Buffer.from('test-only-auth-hook-signature-key').toString('base64');
const payload = {user:{id:'e93c80a4-8a71-4e2d-a8c5-edfe414c97d7',email:'test@example.invalid'},email_data:{email_action_type:'signup' as const,token:'123456'}};
function signed(p = payload) {
  const body=JSON.stringify(p),now=new Date();
  const headers={'webhook-id':'test-event','webhook-timestamp':String(Math.floor(now.getTime()/1000)),'webhook-signature':new Webhook(secret).sign('test-event',now,body)};
  return {body,headers};
}
describe('Sailor six-digit signup verification',()=>{
  it('sends the exact Supabase PIN, not a sign-in link',()=>{
    const messages=authCodeMessages(payload);
    expect(messages).toHaveLength(1);
    const first=messages[0];if(!first)throw new Error('Missing verification message');
    expect(first.text).toContain('\n123456\n');
    expect(first.text).not.toMatch(/https?:\/\//);
    expect(()=>authCodeMessages({...payload,email_data:{...payload.email_data,token:'1234567'}})).toThrow();
  });
  it('accepts signed original bodies and rejects tampering',()=>{
    const {body,headers}=signed();
    expect(verifiedAuthEmail(body,headers,'v1,'+secret).email_data.token).toBe('123456');
    expect(()=>verifiedAuthEmail(body.replace('123456','654321'),headers,secret)).toThrow();
    const standardPayload={...payload,user:{...payload.user,new_email:''},email_data:{...payload.email_data,token_new:''}};
    const raw=JSON.stringify(standardPayload),now=new Date();
    const hs={'webhook-id':'standard-event','webhook-timestamp':String(Math.floor(now.getTime()/1000)),'webhook-signature':new Webhook(secret).sign('standard-event',now,raw)};
    expect(verifiedAuthEmail(raw,hs,secret).email_data.token).toBe('123456');
  });
  it('does not call Resend for unsigned requests',async()=>{
    const send=vi.fn();
    const result=await deliverAuthEmail(new Request('https://sailor.test',{method:'POST',body:JSON.stringify(payload)}),{secret,apiKey:'test',connectionKey:'test'},send);
    expect(result.status).toBe(401);expect(send).not.toHaveBeenCalled();
  });
  it('sends only the authenticated event recipient through Resend',async()=>{
    const event=signed(),send=vi.fn().mockResolvedValue(Response.json({id:'accepted'}));
    const result=await deliverAuthEmail(new Request('https://sailor.test',{method:'POST',...event}),{secret,apiKey:'test',connectionKey:'test'},send);
    expect(result.status).toBe(200);expect(send).toHaveBeenCalledTimes(1);
    const call=send.mock.calls[0];if(!call)throw new Error('No email send');
    const [url,options]=call;
    expect(url).toBe('https://connector-gateway.lovable.dev/resend/emails');
    expect(JSON.parse(options.body).to).toEqual(['test@example.invalid']);
    expect(JSON.parse(options.body).text).toContain('123456');
    expect(options.headers['Idempotency-Key']).toBe('sailor-auth-test-event-0');
  });
});