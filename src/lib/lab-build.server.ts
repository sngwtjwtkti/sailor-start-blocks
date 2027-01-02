// Server-side builder for Sailor Lab games: spec -> one self-contained HTML page. The server never trusts client HTML;
// it validates the spec with the same validator the Lab page uses (public/lab/spec.js) and assembles the page itself.
import specSource from "../../public/lab/spec.js?raw";

type SpecApi = { fromPrompt(p: string): Record<string, unknown>; validate(s: unknown): string[] };

let api: SpecApi | null = null;
export function specApi(): SpecApi {
  if (api) return api;
  const root: Record<string, unknown> = {};
  new Function("window", "globalThis", specSource)(root, root);
  api = root["SailorSpec"] as SpecApi;
  return api;
}

const KITS = new Set(["drive-arena", "runner"]);

/** Fetches the runtime files the Lab page serves from /lab/ (same deploy as this code, so versions always match). */
export async function buildLabHtml(spec: Record<string, unknown>, origin: string): Promise<string> {
  const kit = String(spec["kit"]);
  if (!KITS.has(kit)) throw new Error("Unknown game type");
  const get = async (p: string) => {
    const r = await fetch(new URL(`/lab/${p}`, origin));
    if (!r.ok) throw new Error(`Runtime file missing: ${p}`);
    return r.text();
  };
  const [three, fx, models, shell, game] = await Promise.all(
    ["three.iife.js", "postfx.js", "models.js", `kits/${kit}/shell.html`, `kits/${kit}/game.js`].map(get),
  );
  const safe = (s: string) => s.replace(/<\/script/g, "<\\/script");
  // The spec is JSON inside a <script>; make "<" and U+2028/9 inert so no string can break out of it.
  const json = JSON.stringify(spec).replace(/</g, "\\u003c").replace(/ /g, "\\u2028").replace(/ /g, "\\u2029");
  return shell.replace("/*SPEC*/", () => json).replace("/*THREE*/", () => safe(three)).replace("/*GAME*/", () => safe(`${fx}\n${models}\n${game}`));
}
