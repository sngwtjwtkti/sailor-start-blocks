import {createFileRoute} from '@tanstack/react-router';
import {z} from 'zod';
const Currency=z.string().regex(/^(auto|[A-Z]{3})$/);
export const Route=createFileRoute('/api/credits/prices')({server:{handlers:{GET:async({request})=>{
 const token=request.headers.get('authorization')?.match(/^Bearer (.+)$/i)?.[1];if(!token)return Response.json({error:'Please sign in.'},{status:401});
 const {supabaseAdmin}=await import('@/integrations/supabase/client.server');const {data:a,error:ae}=await supabaseAdmin.auth.getUser(token);if(ae||!a.user)return Response.json({error:'Please sign in again.'},{status:401});
 const chosen=Currency.safeParse(new URL(request.url).searchParams.get('currency')||'auto');if(!chosen.success)return Response.json({error:'Invalid currency.'},{status:400});
 const {data:packs,error}=await supabaseAdmin.from('credit_packs').select('*').eq('active',true).order('sort');if(error)return Response.json({error:'Prices are unavailable.'},{status:503});
 const key=process.env['STRIPE_SECRET_KEY'];const code=chosen.data==='auto'?'usd':chosen.data.toLowerCase();
 const rows=await Promise.all((packs||[]).map(async p=>{
  if(code==='usd')return {...p,currency:'USD',amount:Math.round(Number(p.price_usd)*100),available:true};
  if(!p.price_id||!key)return {...p,currency:code.toUpperCase(),amount:null,available:false};
  const r=await fetch('https://api.stripe.com/v1/prices/'+encodeURIComponent(p.price_id)+'?expand[]=currency_options',{headers:{authorization:'Bearer '+key},signal:AbortSignal.timeout(10000)}).catch(()=>null);
  if(!r?.ok)return {...p,currency:code.toUpperCase(),amount:null,available:false};
  const price=await r.json() as {currency_options?:Record<string,{unit_amount?:number}>,active?:boolean};const amount=price.currency_options?.[code]?.unit_amount;
  return {...p,currency:code.toUpperCase(),amount:amount??null,available:price.active===true&&typeof amount==='number'};
 }));
 return Response.json({packs:rows,adaptive:chosen.data==='auto',message:chosen.data==='auto'?'Stripe offers local currency at checkout where available and confirms the exact total.':rows.some(p=>!p.available)?'This currency is not configured for payments yet. Choose Automatic or USD.':''},{headers:{'cache-control':'no-store'}});
}}}});