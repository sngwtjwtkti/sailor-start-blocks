import { describe, it, expect, afterEach } from 'vitest';
import { gameHost } from './serve-game.server';
const original = process.env['SAILOR_ROOT_DOMAIN'];
afterEach(() => { if (original === undefined) delete process.env['SAILOR_ROOT_DOMAIN']; else process.env['SAILOR_ROOT_DOMAIN'] = original; });
describe('Sailor game addresses', () => {
  it('routes the requested game subdomain on sailor.games', () => {
    delete process.env['SAILOR_ROOT_DOMAIN'];
    expect(gameHost('abc123.sailor.games')).toEqual({ slug: 'abc123', domain: null });
  });
  it('keeps the platform root and www out of game routing', () => {
    delete process.env['SAILOR_ROOT_DOMAIN'];
    expect(gameHost('sailor.games')).toBeNull();
    expect(gameHost('www.sailor.games')).toBeNull();
    expect(gameHost('a.b.sailor.games')).toBeNull();
  });
  it('serves the separate sailor.build creator platform, not a game', () => {
    expect(gameHost('sailor.build')).toBeNull();
    expect(gameHost('www.sailor.build')).toBeNull();
    expect(gameHost('abc123.sailor.games')).toEqual({slug:'abc123',domain:null});
  });
});