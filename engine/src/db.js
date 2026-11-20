"use strict";
const { sourceRelease } = require("./release.js");
// Thin Supabase client for the engine. Uses the service role key, so it must only ever run on the server.
function createDb(url = process.env.SUPABASE_URL, key = process.env.SUPABASE_SERVICE_ROLE_KEY) {
  if (!url || !key) throw new Error("SUPABASE_URL and SUPABASE_SERVICE_ROLE_KEY must be set");
  const base = url.replace(/\/$/, "");
  const H = { apikey: key, Authorization: "Bearer " + key };
  async function rest(path, { method = "GET", body, prefer } = {}) {
    const res = await fetch(base + "/rest/v1/" + path, {
      method, headers: Object.assign({ "content-type": "application/json" }, H, prefer ? { Prefer: prefer } : {}),
      body: body === undefined ? undefined : JSON.stringify(body)
    });
    const text = await res.text();
    if (!res.ok) throw new Error("Database " + method + " " + path.split("?")[0] + " failed (" + res.status + "): " + text.slice(0, 300));
    return text ? JSON.parse(text) : null;
  }
  const q = v => encodeURIComponent(v);
  return {
    rest,
    one: async (table, filter) => (await rest(table + "?" + filter + "&limit=1"))[0] || null,
    list: (table, filter) => rest(table + "?" + filter),
    insert: async (table, row) => (await rest(table, { method: "POST", body: row, prefer: "return=representation" }))[0],
    update: (table, filter, patch) => rest(table + "?" + filter, { method: "PATCH", body: patch, prefer: "return=representation" }),
    // Atomically move a build from queued to running. Returns the row only if this worker won it.
    claim: async (buildId, workerId) => {
      const rows = await rest("rpc/claim_engine_build", { method: "POST", body: { _build: buildId, _worker: workerId, _release: sourceRelease() } });
      return rows[0] || null;
    },
    rpc: (fn, args) => rest("rpc/" + fn, { method: "POST", body: args }),
    download: async (bucket, path) => {
      const res = await fetch(base + "/storage/v1/object/" + bucket + "/" + path.split("/").map(q).join("/"), { headers: H });
      if (!res.ok) throw new Error("Download failed (" + res.status + ")");
      return res.text();
    },
    downloadBytes: async (bucket, path) => {
      const res = await fetch(base + "/storage/v1/object/" + bucket + "/" + path.split("/").map(q).join("/"), { headers: H });
      if (!res.ok) throw new Error("Download failed (" + res.status + ")");
      return Buffer.from(await res.arrayBuffer());
    },
    upload: async (bucket, path, content, type) => {
      const res = await fetch(base + "/storage/v1/object/" + bucket + "/" + path.split("/").map(q).join("/"), {
        method: "POST", headers: Object.assign({ "content-type": type, "x-upsert": "true", "cache-control": "3600" }, H), body: content
      });
      if (!res.ok) throw new Error("Upload failed (" + res.status + "): " + (await res.text()).slice(0, 200));
      return path;
    },
    q
  };
}
module.exports = { createDb };
