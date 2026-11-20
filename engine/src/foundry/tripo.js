'use strict';
// Tripo provider: text -> 3D GLB, with automatic rigging for characters. Registers only when TRIPO_API_KEY is set.
const API = 'https://api.tripo3d.ai/v2/openapi';
const ANIMS = ['preset:idle', 'preset:walk', 'preset:run', 'preset:jump'];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function createTripo({ key = process.env.TRIPO_API_KEY, fetchImpl = globalThis.fetch, pollMs = 3000, timeoutMs = 600000 } = {}) {
  if (!key) return null;
  const call = async (path, body) => {
    const res = await fetchImpl(API + path, { method: body ? 'POST' : 'GET', headers: { Authorization: 'Bearer ' + key, 'Content-Type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
    const j = await res.json().catch(() => ({}));
    if (!res.ok || j.code !== 0) throw new Error('Tripo: ' + (j.message || res.status));
    return j.data;
  };
  const wait = async (id) => {
    const end = Date.now() + timeoutMs;
    for (;;) {
      const t = await call('/task/' + id);
      if (t.status === 'success') return t;
      if (['failed', 'cancelled', 'banned', 'expired'].includes(t.status)) throw new Error('Tripo task ' + t.status);
      if (Date.now() > end) throw new Error('Tripo task timed out');
      await sleep(pollMs);
    }
  };
  const urlOf = (t) => { const o = t.output || {}; return o.pbr_model || o.model || o.base_model; };
  return {
    kinds: ['character', 'prop', 'vehicle', 'building'],
    async generate(req) {
      const prompt = (req.style ? req.style + ' style, ' : '') + req.prompt;
      const made = await call('/task', { type: 'text_to_model', prompt, texture: true, pbr: true });
      let task = await wait(made.task_id);
      if (req.kind === 'character' || req.rig) {
        const rig = await call('/task', { type: 'animate_rig', original_model_task_id: made.task_id, out_format: 'glb' });
        task = await wait(rig.task_id);
        // Bake Studio's standard clips onto the skeleton so the character walks, runs and jumps with no game code.
        const anim = await call('/task', { type: 'animate_retarget', original_model_task_id: rig.task_id, out_format: 'glb', bake_animation: true, animations: ANIMS });
        task = await wait(anim.task_id);
      }
      const url = urlOf(task);
      if (!url) throw new Error('Tripo returned no model');
      const bytes = Buffer.from(await (await fetchImpl(url)).arrayBuffer());
      return { bytes, format: 'glb', ref: task.task_id, meta: { rigged: req.kind === 'character' || !!req.rig, animations: (req.kind === 'character' || req.rig) ? ANIMS : [] } };
    },
  };
}

function registerTripo(foundry, opts) { const p = createTripo(opts); if (p) foundry.registerProvider('tripo', p); return !!p; }
module.exports = { createTripo, registerTripo, ANIMS };
