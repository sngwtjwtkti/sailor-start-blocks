'use strict';
// Shared licensed models, pinned by hash; downloaded once before engine boot, never by a paid build.
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const DIR = path.join(__dirname, '../library/godot/assets');
const HASH = { 'blue-kit': '84d305b19090e00314b62cf3313876e2e7adb1cd53d3440bb8d6c7212d086150', 'red-kit': '1befec485c6c4862c19751a791fd5cafffb7706a60780610f17d978cf76ba447', blue: '95a4a0e8bc1d17de0bc527a81c2e1ef0bbbf09b50a60dc047b584e0a2f5f6dee', red: '9c1834a25c48ee4b6f26dc36095fda1aa9741905b02a7a58a7c089d38c6438a9' };
async function install() {
  for (const color of ['blue', 'red', 'blue-kit', 'red-kit']) {
    const name = `footballer-${color}.${color.endsWith("kit") ? "png" : "glb"}`, target = path.join(DIR, name);
    const valid = b => crypto.createHash('sha256').update(b).digest('hex') === HASH[color];
    if (fs.existsSync(target) && valid(fs.readFileSync(target))) continue;
    const pointer = JSON.parse(fs.readFileSync(target + '.asset.json', 'utf8'));
    const r = await fetch(new URL(pointer.url, 'https://sailor.build'), { signal: AbortSignal.timeout(60000) });
    if (!r.ok) throw new Error('Football model download failed: ' + r.status);
    const b = Buffer.from(await r.arrayBuffer());
    if (!valid(b)) throw new Error('Football model checksum mismatch');
    fs.writeFileSync(target + '.tmp', b); fs.renameSync(target + '.tmp', target);
  }
}
if (require.main === module) install().catch(e => { console.error(e.message); process.exitCode = 1; });
module.exports = { install };