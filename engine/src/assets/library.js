"use strict";
// The asset library: every approved asset is saved once and reused by any game that asks for the same thing.
const crypto = require("crypto");
const norm = s => String(s).toLowerCase().replace(/[^a-z0-9 ]+/g, " ").replace(/\s+/g, " ").trim();
const keyFor = (kind, brief) => crypto.createHash("sha1").update(kind + "|" + norm(brief)).digest("hex").slice(0, 24);

function createLibrary(db) {
  return {
    get: async key => db.one("assets", "key=eq." + db.q(key)),
    put: async row => { try { return await db.insert("assets", row); } catch (e) { if (/duplicate|23505|unique/i.test(e.message)) return null; throw e; } },
    touch: async (key, uses) => db.update("assets", "key=eq." + db.q(key), { uses: (uses || 0) + 1 }).catch(() => {})
  };
}
module.exports = { createLibrary, keyFor, norm };
