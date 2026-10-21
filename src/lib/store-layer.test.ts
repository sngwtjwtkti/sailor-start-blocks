import { describe, it, expect } from 'vitest';
import { withStoreLayer, faviconSvg } from './store-layer';
const page = '<html><head><meta name="theme-color" content="#ff5500"><title>Chicken Run</title></head><body><div id="app"></div></body></html>';
describe('store layer', () => {
  it('gives every game its own favicon from its title and colour', () => {
    const out = withStoreLayer(page);
    expect(out).toContain('rel="icon"');
    expect(faviconSvg('Chicken Run', '#ff5500')).toContain('>C</text>');
    expect(faviconSvg('Chicken Run', '#ff5500')).toContain('#ff5500');
  });
  it('keeps a favicon the game already has', () => {
    const own = page.replace('</head>', '<link rel="icon" href="data:x"></head>');
    expect(withStoreLayer(own).match(/rel="icon"/g)!.length).toBe(1);
  });
  it('adds the splash right after body opens', () => {
    expect(withStoreLayer(page)).toMatch(/<body><style>[\s\S]*id="sl-splash"/);
  });
});
