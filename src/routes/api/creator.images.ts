import { createFileRoute } from '@tanstack/react-router';
import { validateImage, IMAGE_LIMIT } from '@/lib/creator-upload';

export const Route=createFileRoute('/api/creator/images')({server:{handlers:{POST:async({request})=>{
  const token=request.headers.get('authorization')?.match(/^Bearer (.+)$/i)?.[1];
  if(!token)return Response.json({error:'Please sign in.'},{status:401});
  const {supabaseAdmin}=await import('@/integrations/supabase/client.server');
  const {data:auth,error:authError}=await supabaseAdmin.auth.getUser(token);
  if(authError||!auth.user)return Response.json({error:'Please sign in again.'},{status:401});
  if(Number(request.headers.get('content-length')||0)>IMAGE_LIMIT)return Response.json({error:'Choose an image smaller than 5 MB.'},{status:413});
  // Bound the actual streamed body too, not only its untrusted Content-Length.
  const reader=request.body?.getReader();if(!reader)return Response.json({error:'Choose an image.'},{status:400});
  const chunks:Uint8Array[]=[];let size=0;
  for(;;){const {done,value}=await reader.read();if(done)break;size+=value.byteLength;if(size>IMAGE_LIMIT){await reader.cancel();return Response.json({error:'Choose an image smaller than 5 MB.'},{status:413});}chunks.push(value);}
  const bytes=new Uint8Array(size);let offset=0;for(const c of chunks){bytes.set(c,offset);offset+=c.length;}
  let mime;try{mime=validateImage(bytes,request.headers.get('content-type')||'');}catch(e){return Response.json({error:e instanceof Error?e.message:'Invalid image.'},{status:400});}
  const id=crypto.randomUUID(),path=auth.user.id+'/'+id+'.jpg';
  let name='Image';try{name=decodeURIComponent(request.headers.get('x-image-name')||'Image').slice(0,120)||'Image';}catch{return Response.json({error:'Invalid image name.'},{status:400});}
  // Metadata trigger serializes account upload-rate checks before any Storage write.
  const {data,error}=await supabaseAdmin.from('creator_images').insert({id,owner_id:auth.user.id,path,mime,bytes:size,name}).select('id,name,path,mime').single();
  if(error)return Response.json({error:/UPLOAD_RATE_LIMIT/.test(error.message)?'Upload limit reached. Please try later.':/UPLOAD_STORAGE_LIMIT/.test(error.message)?'Your saved images have reached the storage limit.':'Could not save your image.'},{status:/UPLOAD_RATE_LIMIT|UPLOAD_STORAGE_LIMIT/.test(error.message)?429:503});
  const upload=await supabaseAdmin.storage.from('creator-uploads').upload(path,bytes,{contentType:mime,upsert:false});
  if(upload.error){await supabaseAdmin.from('creator_images').delete().eq('id',id);return Response.json({error:'Could not save your image.'},{status:503});}
  return Response.json({image:data},{headers:{'cache-control':'no-store'}});
}}}});