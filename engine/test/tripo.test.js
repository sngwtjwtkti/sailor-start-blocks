'use strict';
const assert = require('assert');
const { createTripo } = require('../src/foundry/tripo');
(async () => {
  assert.strictEqual(createTripo({ key: '' }), null);
  const calls = []; const polls = {};
  const fetchImpl = async (url, o = {}) => {
    calls.push(url + ' ' + (o.body || ''));
    const ok = (data) => ({ ok: true, json: async () => ({ code: 0, data }) });
    if (url.endsWith('/task') ) { const b = JSON.parse(o.body); return ok({ task_id: b.type === 'animate_retarget' ? 'a1' : b.type === 'animate_rig' ? 'r1' : 'm1' }); }
    if (url.includes('/task/')) { const id = url.split('/').pop(); polls[id] = (polls[id] || 0) + 1; return ok(polls[id] < 2 ? { status: 'running' } : { status: 'success', task_id: id, output: { model: 'https://x/' + id + '.glb' } }); }
    return { ok: true, arrayBuffer: async () => new TextEncoder().encode('glb-' + url).buffer };
  };
  const t = createTripo({ key: 'k', fetchImpl, pollMs: 1 });
  const ch = await t.generate({ kind: 'character', prompt: 'fox knight' });
  assert.strictEqual(ch.ref, 'a1'); assert.ok(ch.meta.rigged); assert.ok(calls.some((c) => c.includes('animate_rig'))); assert.ok(calls.some((c) => c.includes('animate_retarget') && c.includes('preset:walk') && c.includes('"original_model_task_id":"r1"')));
  calls.length = 0;
  const pr = await t.generate({ kind: 'prop', prompt: 'wooden chest' });
  assert.strictEqual(pr.ref, 'm1'); assert.ok(!calls.some((c) => c.includes('animate_rig')));
  console.log('tripo: 3 checks passed');
})().catch((e) => { console.error(e); process.exit(1); });
