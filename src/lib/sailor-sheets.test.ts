import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { describe,it,expect,vi } from 'vitest';

function harness() {
  const html=readFileSync('src/app/sailor.html','utf8');
  const dom=new JSDOM('<body><main><button id="opener">Open</button></main></body>',{url:'https://sailor.test',runScripts:'outside-only',pretendToBeVisual:true});
  Object.assign(dom.window,{icon:()=>'',track:()=>{},esc:(v:string)=>v,matchMedia:()=>({matches:true}),scrollTo:vi.fn()});
  dom.window.eval('var $=s=>document.querySelector(s);var $$=(s,p)=>Array.from((p||document).querySelectorAll(s));');
  dom.window.eval(html.slice(html.indexOf('function openSheet(kind,data)'),html.indexOf('function srow(')));
  const opener=dom.window.document.querySelector<HTMLButtonElement>('#opener');
  if(!opener)throw new Error('Missing opener');opener.focus();
  dom.window.eval('sheet(\'<h2>Options</h2><button data-close>Done</button>\')');
  const gesture=(ys:number[])=>{
    const top=dom.window.document.querySelector('.sheet-top');if(!top)throw new Error('Missing sheet');
    ys.forEach((y,i)=>{const event=new dom.window.Event(i===0?'pointerdown':i===ys.length-1?'pointerup':'pointermove',{bubbles:true,cancelable:true});Object.assign(event,{button:0,clientY:y,pointerId:1});top.dispatchEvent(event)});
  };
  return {dom,opener,gesture};
}
describe('Shared Sailor sheet interactions',()=>{
  it('locks the background and restores prior focus and scroll state on Escape',()=>{
    const {dom,opener}=harness();
    expect(dom.window.document.querySelector('main')?.hasAttribute('inert')).toBe(true);
    expect(dom.window.document.body.style.position).toBe('fixed');
    dom.window.document.dispatchEvent(new dom.window.KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
    expect(dom.window.document.querySelector('#sheet')).toBeNull();
    expect(dom.window.document.querySelector('main')?.hasAttribute('inert')).toBe(false);
    expect(dom.window.document.body.style.position).toBe('');
    expect(dom.window.document.activeElement).toBe(opener);dom.window.close();
  });
  it('dismisses a sheet on a downward drag',()=>{
    const {dom,gesture}=harness();gesture([100,260,260]);
    expect(dom.window.document.querySelector('#sheet')).toBeNull();dom.window.close();
  });
  it('snaps a short drag back without dismissing',()=>{
    const {dom,gesture}=harness();gesture([100,112,112]);
    expect(dom.window.document.querySelector('#sheet')).not.toBeNull();
    expect(dom.window.document.querySelector<HTMLElement>('.card')?.style.getPropertyValue('--sheet-y')).toBe('');dom.window.close();
  });
  it('expands on upward drag and cancels interrupted gestures without closing',()=>{
    const {dom,gesture}=harness();gesture([200,100,100]);
    expect(dom.window.document.querySelector('#sheet')?.classList.contains('expanded')).toBe(true);
    const top=dom.window.document.querySelector('.sheet-top');if(!top)throw new Error('Missing sheet');
    for(const [type,y] of [['pointerdown',100],['pointermove',270],['pointercancel',270]] as const){const e=new dom.window.Event(type,{bubbles:true,cancelable:true});Object.assign(e,{button:0,clientY:y,pointerId:1});top.dispatchEvent(e)}
    expect(dom.window.document.querySelector('#sheet')).not.toBeNull();dom.window.close();
  });
  it('cleans up once when replacing sheets and keeps the new sheet modal',()=>{
    const {dom}=harness();const cleanup=vi.fn();Object.assign(dom.window,{cleanup});
    dom.window.eval('document.querySelector("#sheet").cleanup=cleanup;sheet("<h2>Next</h2>");');
    expect(cleanup).toHaveBeenCalledTimes(1);
    expect(dom.window.document.querySelector('main')?.hasAttribute('inert')).toBe(true);
    dom.window.eval('closeSheet(true);closeSheet(true);');
    expect(dom.window.document.querySelector('main')?.hasAttribute('inert')).toBe(false);dom.window.close();
  });
});