import { describe,it,expect,vi,beforeEach,afterEach } from 'vitest';
import type { SupabaseClient } from '@supabase/supabase-js';
import type { Database } from '@/integrations/supabase/types';
import { legalEditSchema,escapeLegalText } from './legal-documents';

const state=vi.hoisted(()=>({user:{id:'verified-owner'},owner:true,row:{slug:'terms',title:'Owner policy',body:'Owner text',published:true,updated_at:'2026-10-20T14:07:00+00:00'},writes:[] as unknown[]}));
vi.mock('@supabase/supabase-js',()=>({createClient:()=>({
  auth:{getUser:async()=>({data:{user:state.user},error:null})},
  rpc:async()=>({data:state.owner,error:null}),
  from:()=>{
    const q={select:()=>q,order:async()=>({data:[state.row],error:null}),eq:()=>q,
      update:(data:unknown)=>{state.writes.push(data);return q},maybeSingle:async()=>({data:state.row,error:null})};return q;
  },
})}));
import { handleAdminRequest } from './sailor-admin.server';
import { handleLegalOwnerRequest,serveLegalPage } from './legal-documents.server';

const input={slug:'terms',title:'Owner policy',body:'Owner text',published:true,updatedAt:'2026-10-20T14:07:00+00:00'};
describe('Owner-managed Sailor policies',()=>{
  beforeEach(()=>{state.owner=true;state.writes=[];state.row={slug:'terms',title:'Owner policy',body:'Owner text',published:true,updated_at:'2026-10-20T14:07:00+00:00'};vi.stubEnv('SUPABASE_URL','https://example.invalid');vi.stubEnv('SUPABASE_PUBLISHABLE_KEY','test-public-key')});
  afterEach(()=>vi.unstubAllEnvs());
  it('blocks unauthenticated policy edits',async()=>{
    const r=await handleAdminRequest(new Request('https://sailor.test/api/sailor-admin?section=legal',{method:'POST',body:JSON.stringify(input)}));
    expect(r.status).toBe(401);expect(state.writes).toHaveLength(0);
  });
  it('blocks a verified non-owner from changing either page',async()=>{
    state.owner=false;
    for(const slug of ['terms','privacy']){
      const r=await handleAdminRequest(new Request('https://sailor.test/api/sailor-admin?section=legal',{method:'POST',headers:{authorization:'Bearer test-session'},body:JSON.stringify({...input,slug})}));
      expect(r.status).toBe(403);
    }
    expect(state.writes).toHaveLength(0);
  });
  it('allows the verified owner to persist title, body and publication state',async()=>{
    const r=await handleAdminRequest(new Request('https://sailor.test/api/sailor-admin?section=legal',{method:'POST',headers:{authorization:'Bearer test-session'},body:JSON.stringify(input)}));
    expect(r.status).toBe(200);expect(state.writes).toEqual([{title:'Owner policy',body:'Owner text',published:true}]);
    expect((await r.json()).document.body).toBe('Owner text');
  });
  it('only permits the two requested pages and cannot publish an empty policy',()=>{
    expect(legalEditSchema.safeParse({...input,slug:'other'}).success).toBe(false);
    expect(legalEditSchema.safeParse({...input,body:' '}).success).toBe(false);
    expect(legalEditSchema.safeParse({...input,body:'',published:false}).success).toBe(true);
  });
  it('renders owner text literally rather than executing scripts',async()=>{
    state.row.body='<script>window.injected=true</script>';
    expect(escapeLegalText(state.row.body)).toBe('&lt;script&gt;window.injected=true&lt;/script&gt;');
    const html=await (await serveLegalPage('terms')).text();
    expect(html).toContain('&lt;script&gt;window.injected=true&lt;/script&gt;');
    expect(html).not.toContain('<script>window.injected=true</script>');
  });
  it('rejects stale edits rather than overwriting another owner tab',async()=>{
    const chain={update:()=>chain,eq:()=>chain,select:()=>chain,maybeSingle:async()=>({data:null,error:null})};
    const client={from:()=>chain} as unknown as SupabaseClient<Database>;
    const r=await handleLegalOwnerRequest(new Request('https://sailor.test',{method:'POST',body:JSON.stringify(input)}),client);
    expect(r.status).toBe(409);
  });
});