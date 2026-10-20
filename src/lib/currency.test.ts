import {describe,it,expect} from 'vitest';
import {minorFactor,usdPaymentAmount} from './currency';
describe('Currency accounting',()=>{
 it('retains USD pack prices in cents',()=>{expect([1000,2500,5000,10000].map(x=>usdPaymentAmount('usd',x))).toEqual([10,25,50,100]);});
 it('never treats foreign payment amounts as USD',()=>{expect(()=>usdPaymentAmount('ils',3700)).toThrow();expect(()=>usdPaymentAmount('jpy',1000)).toThrow();});
 it('formats zero and three decimal currency units correctly',()=>{expect(minorFactor('JPY')).toBe(1);expect(minorFactor('USD')).toBe(100);expect(minorFactor('KWD')).toBe(1000);});
});