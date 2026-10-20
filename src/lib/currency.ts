export const ZERO_DECIMAL=new Set(['BIF','CLP','DJF','GNF','JPY','KMF','KRW','MGA','PYG','RWF','UGX','VND','VUV','XAF','XOF','XPF']);
export function minorFactor(currency:string){return ZERO_DECIMAL.has(currency.toUpperCase())?1:['BHD','JOD','KWD','OMR','TND'].includes(currency.toUpperCase())?1000:100;}
export function usdPaymentAmount(currency:unknown,amount:unknown){
 if(currency!=='usd'||typeof amount!=='number'||!Number.isSafeInteger(amount)||amount<0)throw new Error('Payment is not USD-denominated.');
 return amount/100;
}