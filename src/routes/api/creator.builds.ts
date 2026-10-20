import {createFileRoute} from '@tanstack/react-router';
import {z} from 'zod';

// The standalone Sailor page uses authenticated HTTP rather than client RPC imports.
export const Route=createFileRoute('/api/creator/builds')({server:{handlers:{POST:async({request})=>{
 const token=request.headers.get('authorization')?.match(/^Bearer (.+)$/i)?.[1];
 if(!token)return Response.json({error:'Please sign in.'},{status:401});
 const {supabaseAdmin}=await import('@/integrations/supabase/client.server');
 const {data:auth,error:authError}=await supabaseAdmin.auth.getUser(token);
 if(authError||!auth.user)return Response.json({error:'Please sign in again.'},{status:401});
 const reader=request.body?.getReader();if(!reader)return Response.json({error:'Missing request.'},{status:400});
 const chunks:Uint8Array[]=[];let length=0;
 for(;;){const {done,value}=await reader.read();if(done)break;length+=value.length;if(length>1024){await reader.cancel();return Response.json({error:'Invalid request.'},{status:413});}chunks.push(value);}
 const bytes=new Uint8Array(length);let offset=0;for(const value of chunks){bytes.set(value,offset);offset+=value.length;}
 let parsed;try{parsed=z.object({source_message_id:z.string().uuid()}).strict().safeParse(JSON.parse(new TextDecoder().decode(bytes)));}catch{return Response.json({error:'Invalid request.'},{status:400});}
 if(!parsed.success)return Response.json({error:'Invalid request.'},{status:400});
 const daily=Number(process.env['DAILY_BUILD_LIMIT']||30);
 const {data,error}=await supabaseAdmin.rpc('request_creator_build',{_owner:auth.user.id,_source:parsed.data.source_message_id,_daily_limit:Number.isSafeInteger(daily)&&daily>0?daily:30});
 if(error){const message=error.message;return Response.json({error:/OUT_OF_CREDITS/.test(message)?'OUT_OF_CREDITS: Top up to keep building.':/DAILY_BUILD_LIMIT/.test(message)?'You have reached today’s build limit.':/SOURCE_MESSAGE|GAME_NOT_FOUND/.test(message)?'That request could not be found in your account.':/already active/i.test(message)?'Sailor is already building this game.':'Could not start the build. Please try again.'},{status:/SOURCE_MESSAGE|GAME_NOT_FOUND/.test(message)?403:409});}
 // Polling makes this durable even if the optional wake-up request fails.
 const url=process.env['WORKER_URL'],secret=process.env['WORKER_SECRET'];
 const result=data as {build_id?:string;status?:string}|null;
 if(result?.build_id&&result.status==='queued'&&url&&secret){try{await fetch(new URL('/build',url),{method:'POST',headers:{'content-type':'application/json','x-sailor-secret':secret},body:JSON.stringify({build_id:result.build_id}),signal:AbortSignal.timeout(3000)});}catch{/* Engine's queue poll will pick up the saved request. */}}
 return Response.json(result,{headers:{'cache-control':'no-store'}});
}}}});