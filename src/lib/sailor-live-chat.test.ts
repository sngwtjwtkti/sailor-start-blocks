import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { afterEach, describe, expect, it, vi } from 'vitest';

const html = readFileSync('src/app/sailor.html', 'utf8');
const windows: JSDOM[] = [];
function section(start: string, end: string) { const a = html.indexOf(start), b = html.indexOf(end, a); if (a < 0 || b < 0) throw new Error('Missing chat section'); return html.slice(a, b); }
function harness() {
  const dom = new JSDOM(html, { url: 'https://sailor.test', runScripts: 'outside-only', pretendToBeVisual: true });
  windows.push(dom);
  const g = { id: 'game-1', title: 'Ranch', status: 'building', version: 1 };
  const m = { id: 'msg-1', kind: 'build', role: 'assistant', state: 'running', progress: 2, content: 'Writing part 2', created_at: new Date().toISOString() };
  const build = { id: 'build-1', status: 'running', started_at: new Date(Date.now() - 60000).toISOString(), created_at: new Date(Date.now() - 61000).toISOString(), credits_spent: 2 };
  const getBuild = vi.fn().mockImplementation(async () => ({ ...build }));
  const channel = { on: vi.fn().mockReturnThis(), subscribe: vi.fn().mockReturnThis() };
  const query = { select: vi.fn().mockReturnThis(), eq: vi.fn().mockReturnThis(), order: vi.fn().mockReturnThis(), limit: vi.fn().mockReturnThis(), then: (resolve: (v: unknown) => void) => Promise.resolve({ data: [], error: null }).then(resolve) };
  const sb = { from: vi.fn().mockReturnValue(query), channel: vi.fn().mockReturnValue(channel), removeChannel: vi.fn() };
  const openDetails = vi.fn();
  Object.assign(dom.window, { g, m, build, getBuild, sb, openDetails, icon: () => '<svg></svg>', BOAT_SVG: '<svg></svg>', COIN: '<svg></svg>', esc: (v: unknown) => String(v ?? ''), dur: (s: number) => `${Math.round(s)}s`, fmtCred: (v: number) => String(v),
    autoPause: () => false, autoRes: {}, STEPS: Array(7).fill('step'), STEP_WORDS: Array(6).fill('step'), streamStatus: vi.fn(), tickLive: vi.fn(), who: () => '', msgSheet: vi.fn(), closeSheet: vi.fn(), checkName: (v: string) => v, buildInfo: {}, scrollTo: vi.fn(),
    route: { name: 'chat', id: g.id }, current: () => g, track: vi.fn(), setPane: vi.fn(), paneIndex: 0 });
  dom.window.eval('var $=(s,p)=>(p||document).querySelector(s);var $$=(s,p)=>Array.from((p||document).querySelectorAll(s));');
  return { dom, g, m, build, getBuild, sb, openDetails };
}
afterEach(() => { windows.splice(0).forEach(dom => { const d = dom.window.document.querySelector<HTMLElement & { cleanup?: () => void }>('#dview'); d?.cleanup?.(); dom.window.close(); }); vi.useRealTimers(); });

describe('Live build details', () => {
  it('opens details directly while the build is running', () => {
    const { dom, g, m, openDetails } = harness();
    dom.window.eval(section('function renderMsg(', 'function renderCard('));
    const message = dom.window.eval('renderMsg(g,m,true)') as HTMLElement;
    dom.window.document.body.appendChild(message);
    message.querySelector<HTMLButtonElement>('.details-link')?.click();
    expect(openDetails).toHaveBeenCalledExactlyOnceWith(g, m);
  });
  it('counts active elapsed time before the build finishes', () => {
    const { dom } = harness();
    dom.window.eval(section('function workedSec(', 'async function msgSheet('));
    const seconds = dom.window.eval('workedSec(build)');
    expect(seconds).toBeGreaterThanOrEqual(60);
    expect(seconds).toBeLessThan(65);
    expect(dom.window.eval('workedSec({status:"paused",started_at:"2026-10-24T19:00:00Z",paused_at:"2026-10-24T19:02:00Z"})')).toBe(120);
  });
  it('refreshes actual usage while open and tears down polling and subscriptions on Back', async () => {
    vi.useFakeTimers();
    const { dom, getBuild, build, sb } = harness();
    dom.window.eval(section('function workedSec(', 'async function msgSheet('));
    dom.window.eval(section('async function openDetails(', 'function displayName('));
    await dom.window.eval('openDetails(g,m)');
    expect(sb.channel).toHaveBeenCalledTimes(1);
    build.credits_spent = 9;
    await vi.advanceTimersByTimeAsync(5000);
    expect(getBuild).toHaveBeenCalledTimes(2);
    expect(dom.window.document.querySelector('#dMeta')?.textContent).toContain('9 credits');
    dom.window.document.querySelector<HTMLButtonElement>('#dBack')?.click();
    await vi.advanceTimersByTimeAsync(10000);
    expect(getBuild).toHaveBeenCalledTimes(2);
    expect(sb.removeChannel).toHaveBeenCalledTimes(1);
    expect(dom.window.document.querySelector('#dview')).toBeNull();
  });
  it('closes safely even when its first read is still pending', async () => {
    const { dom, getBuild, build, sb } = harness();
    let resolve: (v: unknown) => void = () => {};
    getBuild.mockImplementationOnce(() => new Promise(r => { resolve = r; }));
    dom.window.eval(section('function workedSec(', 'async function msgSheet('));
    dom.window.eval(section('async function openDetails(', 'function displayName('));
    const pending = dom.window.eval('openDetails(g,m)');
    dom.window.document.querySelector<HTMLButtonElement>('#dBack')?.click();
    resolve(build); await pending;
    expect(sb.channel).not.toHaveBeenCalled();
    expect(dom.window.document.body.style.overflow).toBe('');
  });
});

describe('Project gesture ownership', () => {
  function swipe(dom: JSDOM, target: Element) {
    let move: Event | undefined;
    for (const [type, x] of [['touchstart', 300], ['touchmove', 140], ['touchend', 140]] as const) {
      const e = new dom.window.Event(type, { bubbles: true, cancelable: true });
      Object.assign(e, { touches: type === 'touchend' ? [] : [{ clientX: x, clientY: 600 }], changedTouches: [{ clientX: x, clientY: 600 }] });
      target.dispatchEvent(e); if (type === 'touchmove') move = e;
    }
    return move;
  }
  it('leaves recommendation scrolling to the rail instead of opening preview', () => {
    const { dom } = harness();
    const setPane = vi.fn(); Object.assign(dom.window, { setPane });
    dom.window.eval(section('(function(){\n  // Swipes are tracked', '/* ---------- Boot ---------- */'));
    const chip = dom.window.document.querySelector('[data-improve]'); if (!chip) throw new Error('Missing chip');
    expect(swipe(dom, chip)?.defaultPrevented).toBe(false);
    expect(setPane).not.toHaveBeenCalled();
    const thread = dom.window.document.querySelector('#thread'); if (!thread) throw new Error('Missing thread');
    expect(swipe(dom, thread)?.defaultPrevented).toBe(true);
    expect(setPane).toHaveBeenCalledExactlyOnceWith(1);
  });
});