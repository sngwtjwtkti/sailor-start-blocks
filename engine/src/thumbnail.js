"use strict";
// Reuse the chosen version's existing QA image. Never calls a browser, model, or image API.
const PNG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
function thumbnailBytes(qa) {
  if (!qa || !qa.passed) return null;
  const shots = (qa.screenshots || []).filter(s => typeof s.png === "string");
  const names = ["mid-game", "mid-run", "mid-level", "level-1", "question", "first-launch", "menu", "home"];
  const ordered = names.map(n => shots.find(s => s.name === n)).filter(Boolean).concat(shots);
  for (const shot of ordered) {
    const bytes = Buffer.from(shot.png, "base64");
    if (bytes.length > 24 && bytes.length <= 5 * 1024 * 1024 && bytes.subarray(0, 8).equals(PNG)) return bytes;
  }
  return null;
}
async function saveThumbnail(db, qa, bundlePath, log = console) {
  const bytes = thumbnailBytes(qa);
  if (!bytes) return null;
  const path = bundlePath.replace(/index\.html$/, "thumbnail.png");
  try { await db.upload("game-builds", path, bytes, "image/png"); return path; }
  catch (e) { log.warn("Game screenshot could not be saved", e.message); return null; }
}
module.exports = { thumbnailBytes, saveThumbnail };