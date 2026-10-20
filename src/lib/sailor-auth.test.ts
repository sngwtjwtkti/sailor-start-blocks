import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { describe,it,expect,vi } from 'vitest';

function authHarness() {
  const html=readFileSync('src/app/sailor.html','utf8');
  const dom=new JSDOM(html,{url:'https://sailor.test/',runScripts:'outside-only'});
  const auth={signUp:vi.fn().mockResolvedValue({data:{session:null},error:null}),verifyOtp:vi.fn().mockResolvedValue({data:{session:null},error:null}),resend:vi.fn().mockResolvedValue({error:null}),signInWithOAuth:vi.fn(),signInWithPassword:vi.fn()};
  Object.assign(dom.window,{sb:{auth},toast:vi.fn(),user:null,store:{set:()=>{}},go:()=>{}});
  dom.window.eval('var $=s=>document.querySelector(s);var $$=s=>Array.from(document.querySelectorAll(s));');
  const start=html.indexOf('function redirectURL()');
  const end=html.indexOf('async function loadProfile()',start);
  dom.window.eval(html.slice(start,end));
  return {dom,auth};
}
describe('Sailor password signup code flow',()=>{
  it('requires password signup and waits for verification rather than signing in early',async()=>{
    const {dom,auth}=authHarness();
    await dom.window.eval("createEmailAccount('new@example.invalid','chosen-password')");
    expect(auth.signUp).toHaveBeenCalledWith({email:'new@example.invalid',password:'chosen-password',options:{emailRedirectTo:'https://sailor.test/'}});
    expect(auth.verifyOtp).not.toHaveBeenCalled();
    expect(auth.signInWithPassword).not.toHaveBeenCalled();
    dom.window.close();
  });
  it('only submits exactly six digits to the signup verifier',async()=>{
    const {dom,auth}=authHarness();
    await dom.window.eval("createEmailAccount('new@example.invalid','chosen-password')");
    const input=dom.window.document.querySelector<HTMLInputElement>('#signupCode');
    const form=dom.window.document.querySelector<HTMLFormElement>('#codeForm');
    if(!input||!form)throw new Error('Missing signup form');
    input.value='12345';form.dispatchEvent(new dom.window.Event('submit',{cancelable:true}));
    expect(auth.verifyOtp).not.toHaveBeenCalled();
    input.value='123456';form.dispatchEvent(new dom.window.Event('submit',{cancelable:true}));
    await Promise.resolve();
    expect(auth.verifyOtp).toHaveBeenCalledWith({email:'new@example.invalid',token:'123456',type:'signup'});
    await vi.waitFor(()=>expect(dom.window.document.querySelector<HTMLButtonElement>('#verifyCode')?.disabled).toBe(false));
    dom.window.close();
  });
});