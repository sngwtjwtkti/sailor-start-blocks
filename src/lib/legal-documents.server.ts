import { createClient, type SupabaseClient } from '@supabase/supabase-js';
import type { Database } from '@/integrations/supabase/types';
import sailorHtml from '@/app/sailor.html?raw';
import { escapeLegalText, legalEditSchema } from './legal-documents';

export async function handleLegalOwnerRequest(request: Request, client: SupabaseClient<Database>): Promise<Response> {
  const reply=(value: unknown,status=200)=>Response.json(value,{status,headers:{'cache-control':'no-store'}});
  // Caller is verified as the owner in handleAdminRequest; RLS also protects these queries.
  if(request.method==='GET') {
    const {data,error}=await client.from('legal_documents').select('slug,title,body,published,updated_at').order('slug');
    return error?reply({error:'Could not load legal pages.'},503):reply({documents:data});
  }
  if(request.method!=='POST')return reply({error:'Method not allowed.'},405);
  if(Number(request.headers.get('content-length')??0)>1500000)return reply({error:'Policy text is too large.'},413);
  const raw=await request.text();
  if(raw.length>1500000)return reply({error:'Policy text is too large.'},413);
  let value: unknown;
  try{value=JSON.parse(raw)}catch{return reply({error:'Invalid policy submission.'},400)}
  const parsed=legalEditSchema.safeParse(value);
  if(!parsed.success)return reply({error:parsed.error.issues[0]?.message??'Invalid policy submission.'},400);
  const {slug,title,body,published,updatedAt}=parsed.data;
  const {data,error}=await client.from('legal_documents').update({title,body,published}).eq('slug',slug).eq('updated_at',updatedAt).select('slug,title,body,published,updated_at').maybeSingle();
  if(error)return reply({error:'Could not save this policy.'},503);
  if(!data)return reply({error:'This page changed in another tab. Refresh before saving.'},409);
  return reply({document:data});
}

export async function serveLegalPage(slug: 'terms'|'privacy'): Promise<Response> {
  const url=process.env['SUPABASE_URL'];
  const key=process.env['SUPABASE_PUBLISHABLE_KEY']||process.env['SUPABASE_ANON_KEY'];
  const fallbackTitle=slug==='terms'?'Terms of Service':'Privacy Policy';
  let page: {title:string;body:string;updated_at:string}|null=null;
  let unavailable=false;
  if(url&&key){
    const client=createClient<Database>(url,key,{auth:{persistSession:false,autoRefreshToken:false},global:{fetch:(input,init)=>{
      const h=new Headers(init?.headers);if(key.startsWith('sb_')&&h.get('authorization')===`Bearer ${key}`)h.delete('authorization');h.set('apikey',key);return fetch(input,{...init,headers:h});
    }}});
    const {data,error}=await client.from('legal_documents').select('title,body,updated_at').eq('slug',slug).eq('published',true).maybeSingle();
    page=data;unavailable=Boolean(error);
  }else unavailable=true;
  const title=escapeLegalText(page?.title??fallbackTitle);
  const description=escapeLegalText(`Read Sailor’s ${slug==='terms'?'terms of service':'privacy policy'}.`);
  const styles=sailorHtml.match(/<style>([\s\S]*?)<\/style>/)?.[1]??'';
  const content=page?`<p class="fine">Updated ${escapeLegalText(new Date(page.updated_at).toLocaleDateString('en-US',{timeZone:'UTC',year:'numeric',month:'long',day:'numeric'}))}</p><div class="legal-body">${escapeLegalText(page.body)}</div>`:`<p class="fine">${unavailable?'This page is temporarily unavailable. Please try again later.':'This page has not been published yet.'}</p>`;
  return new Response(`<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${title} — Sailor</title><meta name="description" content="${description}"><meta property="og:title" content="${title} — Sailor"><meta property="og:description" content="${description}"><meta property="og:type" content="website"><meta name="twitter:card" content="summary_large_image">${page?'':'<meta name="robots" content="noindex">'}<link rel="icon" href="/favicon.ico?v=sailor" type="image/x-icon"><link href="https://fonts.googleapis.com/css2?family=Patrick+Hand+SC&family=Instrument+Sans:wght@400;500;600&display=swap" rel="stylesheet"><style>${styles}\n.legal-page{max-width:760px;margin:0 auto;padding:32px 22px 80px}.legal-nav{display:flex;gap:20px;justify-content:space-between;border-bottom:1px solid var(--wave);padding-bottom:20px;margin-bottom:36px}.legal-nav a{color:var(--ink)}.legal-page h1{font-family:var(--display);font-size:2.6rem;line-height:1.15;letter-spacing:0;overflow-wrap:anywhere}.legal-body{white-space:pre-wrap;overflow-wrap:anywhere;line-height:1.8}.legal-page .fine{margin-bottom:26px}</style></head><body><main class="legal-page"><nav class="legal-nav" aria-label="Sailor legal"><a href="/#/home">← Sailor</a><a href="/${slug==='terms'?'Privacy':'Terms'}">${slug==='terms'?'Privacy Policy':'Terms of Service'}</a></nav><h1>${title}</h1>${content}</main></body></html>`,{status:unavailable?503:200,headers:{'content-type':'text/html; charset=utf-8','cache-control':'no-store'}});
}