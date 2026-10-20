import {createFileRoute} from '@tanstack/react-router';
import {z} from 'zod';
import {redactBuildLogs} from '@/lib/admin-access';
const Body=z.object({description:z.string().trim().min(1).max(10000),images:z.array(z.string().uuid()).max(4).default([]),page:z.string().max(200).default('')});
export const Route=createFileRoute('/api/creator/bugs')({server:{handlers:{POST:async({request})=>{
 const token=request.headers.get('authorization')?.match(/^Bearer (.+)$/i)?.[1];if(!token)return Response.json({error:'Please sign in.'},{status:401});
 const {supabaseAdmin}=await import('@/integrations/supabase/client.server');const {data:auth,error:ae}=await supabaseAdmin.auth.getUser(token);if(ae||!auth.user)return Response.json({error:'Please sign in again.'},{status:401});
 if(Number(request.headers.get('content-length')||0)>48000)return Response.json({error:'Report too long.'},{status:413});
 const reader=request.body?.getReader();if(!reader)return Response.json({error:'Add a description.'},{status:400});const chunks:Uint8Array[]=[];let size=0;for(;;){const {done,value}=await reader.read();if(done)break;size+=value.length;if(size>48000){await reader.cancel();return Response.json({error:'Report too long.'},{status:413});}chunks.push(value);}const bytes=new Uint8Array(size);let offset=0;for(const c of chunks){bytes.set(c,offset);offset+=c.length;}const text=new TextDecoder().decode(bytes);let input;try{input=Body.safeParse(JSON.parse(text));}catch{return Response.json({error:'Invalid report.'},{status:400});}if(!input.success)return Response.json({error:'Add a description and up to four images.'},{status:400});
 const ids=[...new Set(input.data.images)];if(ids.length){const {data,error}=await supabaseAdmin.from('creator_images').select('id').eq('owner_id',auth.user.id).in('id',ids);if(error||data?.length!==ids.length)return Response.json({error:'An image is not in your account.'},{status:403});}
 const {data,error}=await supabaseAdmin.from('bug_reports').insert({owner_id:auth.user.id,description:redactBuildLogs(input.data.description),image_ids:ids,page:input.data.page}).select('id,status').single();if(error)return Response.json({error:'Could not save your report. Please try again.'},{status:503});
 return Response.json({report:data},{headers:{'cache-control':'no-store'}});
}}}});