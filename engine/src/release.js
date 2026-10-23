"use strict";
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const ENGINE_VERSION = "1.5.0";
// Source identity is deterministic and cannot be changed by a Railway environment variable.
function sourceRelease(root = path.resolve(__dirname, "..")) {
  const hash = crypto.createHash("sha256");
  const walk = dir => fs.readdirSync(path.join(root, dir)).sort().forEach(name => {
    const file = path.posix.join(dir, name);
    if (file === "library/assets" || file === "library/assets.previous" || file.startsWith("library/.assets-stage-")) return; // downloaded data and atomic refresh staging are not code
    if (fs.statSync(path.join(root, file)).isDirectory()) walk(file);
    else { hash.update(file + "\0"); hash.update(fs.readFileSync(path.join(root, file))); hash.update("\0"); }
  });
  hash.update(fs.readFileSync(path.join(root, "package.json")));
  walk("src"); walk("library");
  if (fs.existsSync(path.join(root, "scripts"))) walk("scripts"); // ingestion logic is part of the approved worker
  return hash.digest("hex");
}
module.exports = { ENGINE_VERSION, sourceRelease };