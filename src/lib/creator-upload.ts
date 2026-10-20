import jpeg from 'jpeg-js';
export const IMAGE_LIMIT = 5 * 1024 * 1024;
export function imageMime(bytes: Uint8Array): 'image/png' | 'image/jpeg' | 'image/webp' | null {
  if (bytes.length >= 8 && [137,80,78,71,13,10,26,10].every((n,i)=>bytes[i]===n)) return 'image/png';
  if (bytes.length >= 3 && bytes[0]===255 && bytes[1]===216 && bytes[2]===255) return 'image/jpeg';
  if (bytes.length >= 12 && String.fromCharCode(...bytes.slice(0,4))==='RIFF' && String.fromCharCode(...bytes.slice(8,12))==='WEBP') return 'image/webp';
  return null;
}
export function validateImage(bytes: Uint8Array, declared: string) {
  if (!bytes.length || bytes.length > IMAGE_LIMIT) throw new Error('Choose an image smaller than 5 MB.');
  const mime=imageMime(bytes);
  // Browser converts supported uploads to a bounded single-frame JPEG; validate the real bytes again here.
  if (mime!=='image/jpeg' || mime!==declared) throw new Error('This image could not be prepared. Please choose it again.');
  try {
    const decoded=jpeg.decode(bytes,{useTArray:true,tolerantDecoding:false,maxResolutionInMP:2.5,maxMemoryUsageInMB:32});
    if(!decoded.width||!decoded.height||decoded.width>1568||decoded.height>1568)throw new Error('Invalid dimensions');
  } catch {throw new Error('This image could not be opened. Please choose another image.');}
  return mime;
}