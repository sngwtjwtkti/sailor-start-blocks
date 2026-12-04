// Firebase Cloud Messaging (HTTP v1) sender for the Sailor Android app. Free to use.
// Needs the FCM_SERVICE_ACCOUNT secret: the JSON key of a Firebase service account.
type SA = { project_id: string; client_email: string; private_key: string };
let cached: { token: string; exp: number } | null = null;

function b64url(buf: ArrayBuffer | string) {
  const bytes = typeof buf === "string" ? new TextEncoder().encode(buf) : new Uint8Array(buf);
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function readSA(): SA | null {
  const raw = process.env["FCM_SERVICE_ACCOUNT"];
  if (!raw) return null;
  try {
    const j = JSON.parse(raw) as SA;
    return j.project_id && j.client_email && j.private_key ? j : null;
  } catch {
    return null;
  }
}

async function accessToken(sa: SA): Promise<string> {
  if (cached && cached.exp > Date.now() + 60_000) return cached.token;
  const now = Math.floor(Date.now() / 1000);
  const head = b64url(JSON.stringify({ alg: "RS256", typ: "JWT" }));
  const claim = b64url(JSON.stringify({ iss: sa.client_email, scope: "https://www.googleapis.com/auth/firebase.messaging", aud: "https://oauth2.googleapis.com/token", iat: now, exp: now + 3600 }));
  const pem = sa.private_key.replace(/-----[^-]+-----/g, "").replace(/\s+/g, "");
  const der = Uint8Array.from(atob(pem), (c) => c.charCodeAt(0));
  const key = await crypto.subtle.importKey("pkcs8", der, { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, ["sign"]);
  const sig = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", key, new TextEncoder().encode(head + "." + claim));
  const r = await fetch("https://oauth2.googleapis.com/token", {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({ grant_type: "urn:ietf:params:oauth:grant-type:jwt-bearer", assertion: head + "." + claim + "." + b64url(sig) }),
  });
  const j = (await r.json()) as { access_token?: string; expires_in?: number };
  if (!j.access_token) throw new Error("fcm auth failed");
  cached = { token: j.access_token, exp: Date.now() + (j.expires_in ?? 3000) * 1000 };
  return cached.token;
}

/** Sends one notification to many Android tokens. Returns how many were sent and which tokens are dead. */
export async function sendFcm(tokens: string[], m: { title: string; body: string; url: string; game?: string; tag: string }) {
  const sa = readSA();
  if (!sa || !tokens.length) return { sent: 0, dead: [] as string[] };
  const at = await accessToken(sa);
  let sent = 0;
  const dead: string[] = [];
  await Promise.all(tokens.map(async (token) => {
    try {
      const r = await fetch(`https://fcm.googleapis.com/v1/projects/${sa.project_id}/messages:send`, {
        method: "POST",
        headers: { authorization: "Bearer " + at, "content-type": "application/json" },
        body: JSON.stringify({ message: { token, notification: { title: m.title, body: m.body }, data: { url: m.url, game: m.game ?? "", tag: m.tag },
          android: { priority: "HIGH", ttl: "86400s", notification: { icon: "ic_stat_sailor", color: "#FFFFFF", channel_id: "sailor", tag: m.tag } } } }),
      });
      if (r.ok) sent++;
      else if (r.status === 404 || r.status === 410) dead.push(token);
    } catch { /* ignore one bad device */ }
  }));
  return { sent, dead };
}
