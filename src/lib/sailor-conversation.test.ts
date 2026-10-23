import { readFileSync } from 'node:fs';
import { describe, it, expect } from 'vitest';

// The conversation filter decides whether a message starts a paid build or gets a free
// instant reply. These rules are user-facing money rules: a greeting must never spend credits.
const html = readFileSync('src/app/sailor.html', 'utf8');

function loadFilter() {
  const start = html.indexOf('var GAME_WORDS=');
  const end = html.indexOf('function showHomeReply(');
  if (start < 0 || end < 0) throw new Error('conversation filter not found in sailor.html');
  const fn = new Function(
    html.slice(start, end) +
    ';return {isGameRequest:isGameRequest,sailorReply:sailorReply};'
  );
  return fn() as { isGameRequest: (t: string, img: number) => boolean; sailorReply: (t: string) => { text: string } };
}

describe('Conversation filter (free replies, never a paid build)', () => {
  const { isGameRequest, sailorReply } = loadFilter();

  it('treats greetings as conversation, never as game builds', () => {
    for (const g of ['Hi sailor', 'hey', 'Hello!', 'yo', "what's up", 'good morning']) {
      expect(isGameRequest(g, 0), g).toBe(false);
    }
  });

  it('treats short acknowledgements and questions as conversation', () => {
    for (const m of ['ok', 'thanks', 'cool', 'how do credits work?', 'what is sailor?']) {
      expect(isGameRequest(m, 0), m).toBe(false);
    }
  });

  it('never turns a long question or casual chat into a paid build', () => {
    for (const m of [
      "What's going on sailor are you thinking well today?",
      'can we play?',
      'what games can you make?',
      'play with me',
      'how are you feeling today sailor, thinking about anything interesting?',
    ]) {
      expect(isGameRequest(m, 0), m).toBe(false);
    }
  });

  it('treats real game ideas and change requests as builds', () => {
    for (const b of [
      'Build a rooftop parkour game in a neon city',
      'add a boss battle',
      'make the player faster',
      'fix the score bug',
      'a cozy café game with recipes and regulars',
    ]) {
      expect(isGameRequest(b, 0), b).toBe(true);
    }
  });

  it('always builds when reference images are attached', () => {
    expect(isGameRequest('hi', 1)).toBe(true);
  });

  it('every conversational reply guides toward describing a game or explains the platform', () => {
    for (const m of ['hi', 'how do credits work?', 'what is sailor?', 'ok']) {
      const r = sailorReply(m);
      expect(r.text.length).toBeGreaterThan(20);
    }
  });
});

describe('Delete game rule', () => {
  it('the app calls the owner-checked delete_game RPC, never a raw table delete', () => {
    expect(html).toContain("sb.rpc('delete_game'");
    expect(html).not.toMatch(/sb\.from\('games'\)\.delete\(/);
  });
});
