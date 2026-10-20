"use strict";
const { sameReferences } = require('./reference-images.js');
const IDLE_MS = 3 * 60 * 1000;
const START_GRACE_MS = 5 * 60 * 1000;
function isStale(build, now = Date.now()) {
  const stamp = build.heartbeat_at || build.started_at;
  return !!stamp && now - Date.parse(stamp) > (build.heartbeat_at ? IDLE_MS : START_GRACE_MS);
}
function codeSize(cp) {
  const st = cp && cp.open;
  const files = st && (st.cur?.game?.files || st.best?.spec?.game?.files || st.pending?.use?.input?.game?.files);
  return files ? Object.values(files).reduce((n, s) => n + (typeof s === "string" ? s.length : 0), 0) : 0;
}
async function loadCheckpoint(db, build) {
  let chosen = null;
  let source = null;
  if (build.checkpoint_path) {
    chosen = JSON.parse(await db.download("game-builds", build.checkpoint_path));
    if(!sameReferences(chosen.image_ids,build.image_ids))throw new Error('Saved checkpoint references do not match this request');
    source = { sourceBuildId: build.id, checkpointPath: build.checkpoint_path };
    if (codeSize(chosen)) return { checkpoint: chosen, ...source };
  }
  // Only recover the same operation, never an unrelated edit or a completed version.
  const rows = await db.list("builds", "game_id=eq." + db.q(build.game_id) + "&owner_id=eq." + db.q(build.owner_id) + "&checkpoint_path=not.is.null&status=in.(failed,paused)&select=id,request,image_ids,checkpoint_path&order=created_at.desc");
  for (const row of rows) {
    if (row.id === build.id || (row.request || "") !== (build.request || "") || !sameReferences(row.image_ids,build.image_ids)) continue;
    const cp = JSON.parse(await db.download("game-builds", row.checkpoint_path));
    if(!sameReferences(cp.image_ids,build.image_ids))continue;
    if (codeSize(cp) > codeSize(chosen)) { chosen = cp; source = { sourceBuildId: row.id, checkpointPath: row.checkpoint_path }; }
  }
  return chosen ? { checkpoint: chosen, ...source } : null;
}
module.exports = { isStale, codeSize, loadCheckpoint, IDLE_MS, START_GRACE_MS };