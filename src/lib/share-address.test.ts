import { runInNewContext } from 'node:vm';
import { describe, expect, it } from 'vitest';
import source from '@/app/sailor.html?raw';

const start = source.indexOf('function gameAddress(');
const functions = source.slice(start, source.indexOf('function editAddress(', start));
const game: { id: string; slug: string; domain_status: string; custom_domain?: string } = { id: 'game-id', slug: 'abc123', domain_status: 'none' };
const share = (ready: boolean, row = game) => runInNewContext(functions + '\nshareAddress(game)', {
  game: row, gameDomainsReady: ready, location: { origin: 'https://sailor.games' },
});

describe('Sailor game sharing', () => {
  it('never substitutes a different copied address while wildcard hosting is unverified', () => {
    expect(share(false)).toBe('https://abc123.sailor.games');
  });
  it('uses the requested game subdomain only after hosting is ready', () => {
    expect(share(true)).toBe('https://abc123.sailor.games');
  });
  it('keeps a verified custom domain working before wildcard hosting is ready', () => {
    expect(share(false, { ...game, domain_status: 'active', custom_domain: 'play.example.com' })).toBe('https://play.example.com');
  });
});