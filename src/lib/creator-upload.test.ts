import {describe,it,expect} from 'vitest';
import jpeg from 'jpeg-js';
import {validateImage,IMAGE_LIMIT} from './creator-upload';
describe('Private creator image validation',()=>{
 it('accepts a real bounded JPEG',()=>{const image=jpeg.encode({width:1,height:1,data:new Uint8Array([10,20,30,255])});expect(validateImage(image.data,'image/jpeg')).toBe('image/jpeg');});
 it('rejects corrupt signatures before any provider call',()=>{expect(()=>validateImage(new Uint8Array([255,216,255,0]),'image/jpeg')).toThrow();});
 it('rejects mismatched type declarations',()=>{const image=jpeg.encode({width:1,height:1,data:new Uint8Array([10,20,30,255])});expect(()=>validateImage(image.data,'image/png')).toThrow();});
 it('rejects images over five megabytes',()=>{expect(IMAGE_LIMIT).toBe(5242880);expect(()=>validateImage(new Uint8Array(5242881),'image/jpeg')).toThrow();});
});