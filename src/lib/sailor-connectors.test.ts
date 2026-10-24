import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { afterEach, describe, expect, it, vi } from 'vitest';

const html = readFileSync('src/app/sailor.html', 'utf8');
const windows: JSDOM[] = [];
type FixtureConfig = { mode: string; rewarded: boolean; interstitial: boolean; sailor_ready: boolean; byo_mask: string | null };
type FixtureBody = { action: string; publisher?: string };
function chunk(start: string, end: string) {
  const from = html.indexOf(start), to = html.indexOf(end, from);
  if (from < 0 || to < 0) throw new Error(`Missing ${start}`);
  return html.slice(from, to);
}
function harness() {
  const dom = new JSDOM(html, { url: 'https://sailor.test', runScripts: 'outside-only', pretendToBeVisual: true });
  windows.push(dom);
  const g = { id: 'game-1', title: 'Ranch', status: 'ready', version: 1 };
  const config: FixtureConfig = { mode: 'off', rewarded: true, interstitial: true, sailor_ready: false, byo_mask: null };
  const adsCall = vi.fn(async (_g: typeof g, body: FixtureBody): Promise<FixtureConfig> => {
    if (body.action === 'sailor') config.mode = 'sailor';
    if (body.action === 'byo') { config.mode = 'byo'; config.byo_mask = 'ca-pub-••••3456'; }
    return { ...config };
  });
  const startBuild = vi.fn().mockResolvedValue(true);
  Object.assign(dom.window, { g, adsCall, startBuild, frames: {}, games: [g], icon: () => '<svg></svg>', BOAT_SVG: '<svg></svg>',
    current: () => g, findGame: () => g, who: () => '<div>Sailor</div>', renderChat: vi.fn(), rerender: vi.fn(), track: vi.fn(),
    toast: vi.fn(), esc: (v: unknown) => String(v ?? ''), matchMedia: () => ({ matches: true }), scrollTo: vi.fn(),
    publishError: (e: Error) => e.message, lastKey: '', lastStructure: '', closeMenu: vi.fn(), route: { name: 'chat', id: g.id } });
  dom.window.eval('var $=(s,p)=>(p||document).querySelector(s);var $$=(s,p)=>Array.from((p||document).querySelectorAll(s));');
  dom.window.eval(chunk('function openSheet(kind,data)', 'function srow('));
  dom.window.eval(chunk('function sheetIsOpen(', 'function publishSheet('));
  dom.window.eval(chunk('var CONNECTORS=', '// Preview always uses'));
  dom.window.eval(chunk('function attachmentSheet(', "['home','chat'].forEach"));
  dom.window.eval(chunk('var GAME_WORDS=', 'function showHomeReply('));
  return { dom, g, config, adsCall, startBuild };
}
afterEach(() => { windows.splice(0).forEach(dom => { dom.window.eval('closeSheet(true)'); dom.window.close(); }); vi.useRealTimers(); });

describe('Connector setup and paid-build routing', () => {
  it('keeps connector enablement and credential questions free', () => {
    const { dom } = harness();
    for (const text of ['Enable Sailor Ads', 'Connect my Google ad account', 'Add the AdSense connector', 'Where do I input my ads credentials?', 'Turn on ads']) {
      expect(dom.window.eval(`isGameRequest(${JSON.stringify(text)},0)`), text).toBe(false);
      expect(dom.window.eval(`connectorIntent(${JSON.stringify(text)})`), text).toBe('setup');
    }
  });
  it('separates ad placement work from account setup', () => {
    const { dom } = harness();
    for (const text of ['Let players watch an ad to get an extra life', 'Add rewarded ads between rounds']) {
      expect(dom.window.eval(`connectorIntent(${JSON.stringify(text)})`), text).toBe('placement');
    }
    expect(dom.window.eval('isGameRequest("Build a racing game with ads",0)')).toBe(true);
  });
  it('requires a connected account and explicit continuation before paid placement work', async () => {
    const { dom, g, startBuild } = harness();
    Object.assign(dom.window, { req: { intent: 'placement', text: 'Add rewarded ads', message: { id: 'source-7' }, config: { mode: 'off' }, busy: false } });
    await dom.window.eval('continueConnectorRequest(g,req)');
    expect(startBuild).not.toHaveBeenCalled();
    await dom.window.eval('adsCall(g,{action:"sailor"})');
    dom.window.eval('req.config={mode:"sailor"};connectorRequests[g.id]=req');
    await dom.window.eval('continueConnectorRequest(g,req)');
    expect(startBuild).toHaveBeenCalledExactlyOnceWith(g, 'Add rewarded ads', 'source-7');
  });
  it('prevents double continuation from starting duplicate paid builds', async () => {
    const { dom, startBuild } = harness();
    await dom.window.eval('adsCall(g,{action:"sailor"})');
    dom.window.eval('req={intent:"placement",text:"Add rewarded ads",message:{id:"source-7"},config:{mode:"sailor"},busy:false};connectorRequests[g.id]=req');
    await Promise.all([dom.window.eval('continueConnectorRequest(g,req)'), dom.window.eval('continueConnectorRequest(g,req)')]);
    expect(startBuild).toHaveBeenCalledTimes(1);
  });
});

describe('Composer connection actions', () => {
  it('opens Upload and then the existing reference image picker', () => {
    const { dom } = harness();
    const picker = dom.window.document.querySelector<HTMLInputElement>('#chatImages');
    if (!picker) throw new Error('Missing picker');
    const click = vi.spyOn(picker, 'click');
    dom.window.eval('attachmentSheet("chat")');
    dom.window.document.querySelector<HTMLButtonElement>('[data-attachment="upload"]')?.click();
    expect(click).toHaveBeenCalledTimes(1);
    expect(dom.window.document.querySelector('#sheet')).toBeNull();
  });
  it('enables Sailor Ads without credential entry or paid work', async () => {
    const { dom, adsCall, startBuild, g } = harness();
    await dom.window.eval('connectorsSheet(g)');
    dom.window.document.querySelector<HTMLButtonElement>('[data-connector="sailor"]')?.click();
    await vi.waitFor(() => expect(adsCall).toHaveBeenCalledWith(g, { action: 'sailor' }));
    expect(startBuild).not.toHaveBeenCalled();
  });
  it('sends BYO credentials only to the verified endpoint and clears them after saving', async () => {
    const { dom, adsCall, g } = harness();
    await dom.window.eval('adsSheet(g,"byo")');
    const input = dom.window.document.querySelector<HTMLInputElement>('#adPub');
    if (!input) throw new Error('Missing credentials field');
    input.value = 'ca-pub-1234567890123456';
    dom.window.document.querySelector('#adByo')?.dispatchEvent(new dom.window.Event('submit', { bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(adsCall).toHaveBeenCalledWith(g, { action: 'byo', publisher: 'ca-pub-1234567890123456' }));
    await vi.waitFor(() => expect(input.value).toBe(''));
    expect(dom.window.localStorage.length).toBe(0);
  });
  it('never reopens a dismissed connector sheet after an enable request', async () => {
    const { dom, adsCall } = harness();
    await dom.window.eval('connectorsSheet(g)');
    let resolve: (v: FixtureConfig) => void = () => {};
    adsCall.mockImplementationOnce(() => new Promise<FixtureConfig>(r => { resolve = r; }));
    dom.window.document.querySelector<HTMLButtonElement>('[data-connector="sailor"]')?.click();
    dom.window.eval('closeSheet(true)');
    resolve({ mode: 'sailor', rewarded: true, interstitial: true, sailor_ready: false, byo_mask: null });
    await new Promise(r => setTimeout(r, 0));
    expect(dom.window.document.querySelector('#sheet')).toBeNull();
  });
});