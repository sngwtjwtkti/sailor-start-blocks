import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { afterEach, describe, expect, it, vi } from 'vitest';

const html = readFileSync('src/app/sailor.html', 'utf8');
const windows: JSDOM[] = [];

function harness() {
  const dom = new JSDOM(html, { url: 'https://sailor.test/', runScripts: 'outside-only', pretendToBeVisual: true });
  windows.push(dom);
  const publicResult = { data: { id: 'game-1', is_public: true }, error: null as null | { message: string } };
  const app = { game_id: 'game-1', status: 'queued', version_code: 1 };
  const query = {
    update: vi.fn().mockReturnThis(), eq: vi.fn().mockReturnThis(), select: vi.fn().mockReturnThis(),
    single: vi.fn().mockReturnThis(), maybeSingle: vi.fn().mockReturnThis(),
    abortSignal: vi.fn().mockResolvedValue(publicResult),
  };
  const rpcQuery = { abortSignal: vi.fn().mockResolvedValue({ data: app, error: null }) };
  const sb = { from: vi.fn().mockReturnValue(query), rpc: vi.fn().mockReturnValue(rpcQuery) };
  const g = { id: 'game-1', owner_id: 'creator-1', title: 'My game', slug: 'my-game', version: 2, is_public: false };
  const track = vi.fn();
  Object.assign(dom.window, {
    sb, g, user: { id: 'creator-1' }, profile: { plan: 'creator' }, isOwner: false,
    track, icon: () => '', esc: (s: unknown) => String(s ?? ''),
    gameDomainsReady: true, gameAddress: () => 'https://my-game.sailor.games',
    shareAddress: () => 'https://my-game.sailor.games', editAddress: vi.fn(), domainFlow: vi.fn(),
    matchMedia: () => ({ matches: true }), scrollTo: vi.fn(),
    current: () => g, go: vi.fn(), renderChat: vi.fn(), modes: {},
  });
  dom.window.eval('var $=(s,p)=> (p||document).querySelector(s);var $$=(s,p)=>Array.from((p||document).querySelectorAll(s));');
  dom.window.eval(html.slice(html.indexOf('function withTimeout('), html.indexOf('var $=function')));
  dom.window.eval(html.slice(html.indexOf('function openSheet(kind,data)'), html.indexOf('function srow(')));
  dom.window.eval(html.slice(html.indexOf('function isCreator()'), html.indexOf('async function gameFiles(')));
  dom.window.eval(html.slice(html.indexOf('function sheetIsOpen('), html.indexOf("$('#homeBtn').addEventListener")));
  return { dom, sb, query, rpcQuery, g, track };
}

afterEach(() => {
  for (const dom of windows.splice(0)) { dom.window.eval('closeSheet(true)'); dom.window.close(); }
  vi.useRealTimers();
});

describe('Sailor confirmed web publishing', () => {
  it('does not copy or substitute an unhosted address after saving publication', async () => {
    const { dom, g } = harness();
    dom.window.eval('gameDomainsReady=false');
    const writeText = vi.fn();
    Object.defineProperty(dom.window.navigator, 'clipboard', { value: { writeText } });
    dom.window.eval('publishSheet(g)');
    dom.window.document.querySelector<HTMLButtonElement>('#pubGo')?.click();
    await vi.waitFor(() => expect(g.is_public).toBe(true));
    await new Promise(r => setTimeout(r, 0));
    expect(writeText).not.toHaveBeenCalled();
  });
  it('saves public state for the signed-in game owner before updating local state', async () => {
    const { dom, query, g, track } = harness();
    await dom.window.eval('ensureGamePublic(g)');
    expect(query.update).toHaveBeenCalledWith({ is_public: true });
    expect(query.eq.mock.calls).toEqual([['id', 'game-1'], ['owner_id', 'creator-1']]);
    expect(g.is_public).toBe(true);
    expect(track).toHaveBeenCalledWith('game_published', { game: 'game-1' });
  });

  it('does not pretend to publish when the update returns no confirmed game', async () => {
    const { dom, query, g, track } = harness();
    query.abortSignal.mockResolvedValue({ data: null, error: null });
    await expect(dom.window.eval('ensureGamePublic(g)')).rejects.toThrow();
    expect(g.is_public).toBe(false);
    expect(track).not.toHaveBeenCalled();
  });

  it('does not issue a public update without a signed-in user', async () => {
    const { dom, sb, g } = harness();
    dom.window.eval('user=null');
    await expect(dom.window.eval('ensureGamePublic(g)')).rejects.toThrow();
    expect(sb.from).not.toHaveBeenCalled();
    expect(g.is_public).toBe(false);
  });

  it('keeps the game published when clipboard permission is denied', async () => {
    const { dom, g, query } = harness();
    const writeText = vi.fn().mockRejectedValue(new Error('clipboard denied'));
    Object.defineProperty(dom.window.navigator, 'clipboard', { value: { writeText } });
    dom.window.eval('publishSheet(g)');
    dom.window.document.querySelector<HTMLButtonElement>('#pubGo')?.click();
    await vi.waitFor(() => expect(writeText).toHaveBeenCalled());
    expect(g.is_public).toBe(true);
    expect(query.update).toHaveBeenCalledTimes(1);
    dom.window.document.querySelector<HTMLButtonElement>('#pubGo')?.click();
    await vi.waitFor(() => expect(writeText).toHaveBeenCalledTimes(2));
    expect(query.update).toHaveBeenCalledTimes(1);
  });

  it('prevents a double click from issuing duplicate publication requests and permits retry after failure', async () => {
    const { dom, query, g } = harness();
    let resolve: (value: unknown) => void = () => {};
    query.abortSignal.mockImplementationOnce(() => new Promise(r => { resolve = r; }));
    dom.window.eval('publishSheet(g)');
    const b = dom.window.document.querySelector<HTMLButtonElement>('#pubGo');
    if (!b) throw new Error('Missing publishing control');
    b.click(); b.click();
    expect(query.update).toHaveBeenCalledTimes(1);
    expect(b.disabled).toBe(true);
    resolve({ data: null, error: { message: 'permission denied' } });
    await vi.waitFor(() => expect(b.disabled).toBe(false));
    expect(g.is_public).toBe(false);
    b.click();
    await vi.waitFor(() => expect(g.is_public).toBe(true));
    expect(query.update).toHaveBeenCalledTimes(2);
  });
});

describe('Sailor Android publishing actions', () => {
  it('uses backend entitlement rather than blocking a free-plan unlimited account in the sheet', async () => {
    const { dom, sb, g, track } = harness();
    dom.window.eval("profile={plan:'free'};isOwner=false");
    await dom.window.eval('androidSheet(g,null)');
    dom.window.document.querySelector<HTMLButtonElement>('#droidGo')?.click();
    await vi.waitFor(() => expect(sb.rpc).toHaveBeenCalledWith('request_android_build', { _game: 'game-1' }));
    await vi.waitFor(() => expect(track).toHaveBeenCalledWith('android_requested', { game: 'game-1' }));
    expect(g.is_public).toBe(true);
  });

  it('honors a denied Android entitlement without reporting a queued request, and permits retry', async () => {
    const { dom, sb, rpcQuery, track } = harness();
    rpcQuery.abortSignal.mockResolvedValue({ data: null, error: { message: 'PLAN_REQUIRED' } });
    await dom.window.eval('androidSheet(g,null)');
    const b = dom.window.document.querySelector<HTMLButtonElement>('#droidGo');
    if (!b) throw new Error('Missing Android control');
    b.click();
    await vi.waitFor(() => expect(sb.rpc).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(b.disabled).toBe(false));
    expect(track).not.toHaveBeenCalledWith('android_requested', expect.anything());
    b.click();
    await vi.waitFor(() => expect(sb.rpc).toHaveBeenCalledTimes(2));
  });

  it('does not queue Android packaging when publishing fails', async () => {
    const { dom, query, sb, g } = harness();
    query.abortSignal.mockResolvedValue({ data: null, error: { message: 'permission denied' } });
    await dom.window.eval('androidSheet(g,null)');
    dom.window.document.querySelector<HTMLButtonElement>('#droidGo')?.click();
    await vi.waitFor(() => expect(query.update).toHaveBeenCalledTimes(1));
    expect(sb.rpc).not.toHaveBeenCalled();
    expect(g.is_public).toBe(false);
  });

  it('uses the confirmed queue response without requesting an additional version', async () => {
    const { dom, sb, track } = harness();
    await dom.window.eval('androidSheet(g,null)');
    const render = vi.fn();
    Object.assign(dom.window, { androidSheet: render });
    dom.window.document.querySelector<HTMLButtonElement>('#droidGo')?.click();
    await vi.waitFor(() => expect(render).toHaveBeenCalled());
    expect(render.mock.calls[0]?.[1]).toEqual({ game_id: 'game-1', status: 'queued', version_code: 1 });
    expect(sb.rpc).toHaveBeenCalledTimes(1);
    expect(track).toHaveBeenCalledWith('android_requested', { game: 'game-1' });
  });

  it('does not reopen the Android sheet if it was dismissed during a request', async () => {
    const { dom, rpcQuery } = harness();
    let resolve: (value: unknown) => void = () => {};
    rpcQuery.abortSignal.mockImplementation(() => new Promise(r => { resolve = r; }));
    await dom.window.eval('androidSheet(g,null)');
    const render = vi.fn(); Object.assign(dom.window, { androidSheet: render });
    dom.window.document.querySelector<HTMLButtonElement>('#droidGo')?.click();
    await vi.waitFor(() => expect(rpcQuery.abortSignal).toHaveBeenCalled());
    dom.window.eval('closeSheet(true)');
    resolve({ data: { game_id: 'game-1', status: 'queued' }, error: null });
    await new Promise(r => setTimeout(r, 0));
    expect(render).not.toHaveBeenCalled();
  });

  it('aborts the Android loading request on dismissal without reopening it', async () => {
    const { dom, query } = harness();
    let signal: AbortSignal | undefined;
    query.abortSignal.mockImplementation((s: AbortSignal) => { signal = s; return new Promise(() => {}); });
    dom.window.eval('androidSheet(g)');
    expect(signal?.aborted).toBe(false);
    dom.window.eval('closeSheet(true)');
    expect(signal?.aborted).toBe(true);
  });

  it('stops Android progress polling when the sheet closes', async () => {
    vi.useFakeTimers();
    const { dom, sb } = harness();
    await dom.window.eval("androidSheet(g,{status:'queued',game_id:g.id})");
    dom.window.eval('closeSheet(true)');
    await vi.advanceTimersByTimeAsync(10000);
    expect(sb.from).not.toHaveBeenCalled();
  });
});