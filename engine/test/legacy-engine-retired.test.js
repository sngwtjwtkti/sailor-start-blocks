'use strict';
const assert = require('assert');
delete process.env.SAILOR_LEGACY_BUILD_ENGINE;
const { runBuild } = require('../src/pipeline.js');

(async () => {
  const rows = {
    builds: [{ id: 'b1', game_id: 'g1', message_id: 'm1', status: 'queued' }],
    games: [{ id: 'g1', status: 'building' }],
    game_versions: [{ game_id: 'g1', version: 1 }],
    messages: [{ id: 'm1', state: 'running', progress: 0 }],
  };
  const db = {
    q: encodeURIComponent,
    one: async (table, filter) => rows[table].find(r => filter.includes('id=eq.' + encodeURIComponent(r.id))) || null,
    update: async (table, filter, patch) => {
      const row = rows[table].find(r => filter.includes('id=eq.' + encodeURIComponent(r.id)) &&
        (!filter.includes('status=eq.queued') || r.status === 'queued') &&
        (!filter.includes('status=eq.building') || r.status === 'building'));
      if (!row) return [];
      Object.assign(row, patch);
      return [row];
    },
    list: async (table, filter) => rows[table].filter(r => filter.includes('game_id=eq.' + encodeURIComponent(r.game_id))),
  };
  const result = await runBuild('b1', { db, log: console });
  assert.strictEqual(result.paused, true);
  assert.strictEqual(result.reason, 'LEGACY_ENGINE_RETIRED');
  assert.strictEqual(rows.builds[0].status, 'paused');
  assert.strictEqual(rows.builds[0].error, 'LEGACY_ENGINE_RETIRED');
  assert.strictEqual(rows.games[0].status, 'ready');
  assert.strictEqual(rows.messages[0].state, 'paused');
  assert.match(rows.messages[0].content, /do not retry until the Rust Sailor Engine is enabled/);
  console.log('legacy engine retirement guard: 7 checks passed');
})().catch(e => { console.error(e); process.exitCode = 1; });
