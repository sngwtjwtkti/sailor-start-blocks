"use strict";
// Feature-flagged entry to the native Rust engine. Off by default: nothing in the legacy pipeline calls this unless
// SAILOR_NATIVE_ENGINE=1 and the binary exists. It builds and judges a project; it does NOT publish a playable game
// (no browser/phone player exists yet), so the pipeline must not present its output as a shipped build.
const fs = require("fs"), os = require("os"), path = require("path");
const { execFileSync } = require("child_process");
const { ToolHost } = require("./toolhost.js");
const { buildWithTools } = require("./agent.js");

const binPath = () => process.env.SAILOR_NATIVE_BIN || "";
const enabled = () => process.env.SAILOR_NATIVE_ENGINE === "1" && !!binPath() && fs.existsSync(binPath());

function seedProject(bin, dir, starterGame) {
  execFileSync(bin, ["--convert-game", starterGame, "--out", dir], { stdio: "pipe" });
}
function readTree(dir, base = dir, out = {}) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) readTree(p, base, out); else out[path.relative(base, p)] = fs.readFileSync(p, "utf8");
  }
  return out;
}
async function buildNative({ prompt, request, claude, starterGame, bin = binPath(), rounds, log = console, onStep }) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "sailor-native-"));
  seedProject(bin, dir, starterGame);
  const host = new ToolHost(bin, dir);
  try {
    const r = await buildWithTools({ host, claude, prompt, request, rounds, log, onStep });
    return { ...r, files: readTree(dir), dir };
  } finally { host.close(); }
}
module.exports = { enabled, buildNative, ToolHost };
