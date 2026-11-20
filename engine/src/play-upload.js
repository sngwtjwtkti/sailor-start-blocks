"use strict";
// Uploads a signed .aab to the CREATOR's own Google Play Console via the Android Publisher v3 API,
// using the service-account JSON key they gave Sailor. Sailor never owns the listing.
const crypto = require("crypto");
const TRACKS = new Set(["internal", "alpha", "beta", "production"]);
const API = "https://androidpublisher.googleapis.com";

function parseKey(json) {
  let k; try { k = typeof json === "string" ? JSON.parse(json) : json; } catch { throw new Error("That file is not a Google service account key"); }
  if (!k || k.type !== "service_account" || !k.client_email || !/BEGIN PRIVATE KEY/.test(k.private_key || ""))
    throw new Error("That file is not a Google service account key");
  return { client_email: k.client_email, private_key: k.private_key, token_uri: k.token_uri || "https://oauth2.googleapis.com/token" };
}

function signedJwt(key, now = Math.floor(Date.now() / 1000)) {
  const b = (o) => Buffer.from(JSON.stringify(o)).toString("base64url");
  const body = b({ alg: "RS256", typ: "JWT" }) + "." + b({ iss: key.client_email, scope: "https://www.googleapis.com/auth/androidpublisher", aud: key.token_uri, iat: now, exp: now + 3600 });
  return body + "." + crypto.createSign("RSA-SHA256").update(body).sign(key.private_key).toString("base64url");
}

async function call(fetchImpl, url, opts, what) {
  const r = await fetchImpl(url, opts);
  const t = await r.text();
  if (!r.ok) {
    if (r.status === 401 || r.status === 403) throw new Error("Google Play refused the key: give this service account Release access in Play Console → Users and permissions");
    if (r.status === 404) throw new Error("Google Play has no app with this package name yet: create it once in Play Console, then publish again");
    throw new Error(what + " failed (" + r.status + ")");
  }
  return t ? JSON.parse(t) : {};
}

async function uploadToPlay({ keyJson, packageName, aab, track = "internal", releaseName, fetchImpl = fetch }) {
  if (!TRACKS.has(track)) throw new Error("Unknown Play track");
  const key = parseKey(keyJson);
  const tok = await call(fetchImpl, key.token_uri, { method: "POST", headers: { "content-type": "application/x-www-form-urlencoded" },
    body: "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion=" + signedJwt(key) }, "Google sign-in");
  const H = { authorization: "Bearer " + tok.access_token };
  const base = API + "/androidpublisher/v3/applications/" + encodeURIComponent(packageName);
  const edit = await call(fetchImpl, base + "/edits", { method: "POST", headers: H }, "Starting the Play release");
  const e = base + "/edits/" + edit.id;
  const bundle = await call(fetchImpl, API + "/upload/androidpublisher/v3/applications/" + encodeURIComponent(packageName) + "/edits/" + edit.id + "/bundles?uploadType=media",
    { method: "POST", headers: Object.assign({ "content-type": "application/octet-stream" }, H), body: aab }, "Uploading the app");
  await call(fetchImpl, e + "/tracks/" + track, { method: "PUT", headers: Object.assign({ "content-type": "application/json" }, H),
    body: JSON.stringify({ track, releases: [{ name: releaseName || String(bundle.versionCode), versionCodes: [String(bundle.versionCode)], status: track === "production" ? "completed" : "completed" }] }) }, "Choosing the release track");
  await call(fetchImpl, e + ":commit", { method: "POST", headers: H }, "Sending the release");
  return { versionCode: bundle.versionCode, track };
}

module.exports = { uploadToPlay, parseKey, signedJwt, TRACKS };
