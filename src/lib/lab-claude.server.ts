// Sailor Lab: turn any typed idea into a validated game spec with one small Claude call.
// Flow: Claude -> validate -> (problems sent back once) -> deterministic keyword compiler as the guaranteed fallback.
// A spec that fails validation is never returned. No key / no credits / any error => the keyword spec, never a failure.
export type SpecApi = { fromPrompt(p: string): Record<string, unknown>; validate(s: unknown): string[] };
export type Call = (system: string, messages: { role: "user" | "assistant"; content: string }[]) => Promise<string>;

export const SYSTEM = `You turn a player's game idea into ONE JSON object for a Sailor game kit. Output the JSON object only, no prose, no code fences.
Choose the kit: "drive-arena" (drive a vehicle around an arena and run over enemies who throw things) or "runner" (a 3-lane endless runner: swipe lanes, jump, slide, collect coins). Anything else: pick the closest kit and add a short "notes" string about the gap.
Pick ONLY from these registries; any other value is rejected:
- arena.theme: meadow | snow | desert
- drive-arena: player.vehicle sportscar|pickup|taxi; enemy.model monkey|penguin|alien; enemy.throw.projectile and projectile.model banana|snowball|tomato|rock
- runner: player.character monkey|penguin|alien; track.obstacles is a non-empty subset of ["low","tall","bar"] (low=jump, tall=change lane, bar=slide)
Ranges: drive-arena arena.half 14-40, player.maxSpeed 8-28, enemy.maxAlive 2-14, enemy.total 6-80 (>= rules.win.kills), enemy.spawnEvery 0.5-5, enemy.throw.every 1-8, enemy.throw.range 10-60, projectile.hitRadius 1-3, rules.win.kills 3-60, rules.lose.hits 1-12.
runner: player.speed 6-16, player.maxSpeed 12-30, track.gap 12-30, track.coinEvery 0-12, rules.win.distance 150-3000, rules.lose.lives 1-8.
Use the player's own numbers exactly (hits, lives, kills, meters). Keep text short, in the player's language. Colors are "#rrggbb".
drive-arena shape: {"kit":"drive-arena","title":str,"prompt":str,"arena":{"half":24,"theme":str},"player":{"vehicle":str,"color":str,"maxSpeed":17},"enemy":{"model":str,"noun":str,"nouns":str,"verb":str,"maxAlive":7,"total":30,"spawnEvery":1.5,"splat":[str,str],"throw":{"projectile":str,"every":2.8,"range":34}},"projectile":{"model":str,"hitRadius":1.7,"emoji":str,"hitLabel":str,"splat":str},"rules":{"win":{"kills":12},"lose":{"hits":4}},"text":{"kill":str,"start":str,"win":str,"lose":str,"brake":str}}
runner shape: {"kit":"runner","title":str,"prompt":str,"arena":{"theme":str},"player":{"character":str,"scale":1,"speed":11,"maxSpeed":22},"track":{"obstacles":[...],"gap":16,"coinEvery":5,"coinEmoji":str},"rules":{"win":{"distance":600},"lose":{"lives":3}},"hud":{"label":"Distance"},"text":{"start":str,"win":str,"lose":str}}`;

export function extractJson(text: string): unknown {
  const t = text.trim().replace(/^```(?:json)?/i, "").replace(/```$/, "").trim();
  const a = t.indexOf("{"), b = t.lastIndexOf("}");
  if (a < 0 || b <= a) return null;
  try { return JSON.parse(t.slice(a, b + 1)); } catch { return null; }
}

export async function makeSpec(prompt: string, api: SpecApi, call: Call | null): Promise<{ spec: Record<string, unknown>; source: "claude" | "keywords"; problems?: string[] }> {
  const fallback = () => ({ spec: api.fromPrompt(prompt), source: "keywords" as const });
  if (!call) return fallback();
  try {
    const msgs: { role: "user" | "assistant"; content: string }[] = [{ role: "user", content: `Player idea: ${prompt.slice(0, 400)}` }];
    let last: string[] = [];
    for (let attempt = 0; attempt < 2; attempt++) {
      const out = await call(SYSTEM, msgs);
      const spec = extractJson(out) as Record<string, unknown> | null;
      if (spec && typeof spec === "object") {
        spec["prompt"] = prompt.slice(0, 400);
        delete spec["notes"];
        const problems = api.validate(spec);
        if (!problems.length) return { spec, source: "claude" };
        last = problems;
        msgs.push({ role: "assistant", content: out }, { role: "user", content: `Rejected: ${problems.slice(0, 8).join("; ")}. Return the corrected JSON object only.` });
      } else {
        last = ["not a JSON object"];
        msgs.push({ role: "assistant", content: out }, { role: "user", content: "That was not a JSON object. Return the JSON object only." });
      }
    }
    return { ...fallback(), problems: last };
  } catch { return fallback(); }
}

/** One non-streaming Anthropic call, small model, hard timeout. Returns null when no key is configured. */
export function anthropicCall(key: string | undefined): Call | null {
  if (!key) return null;
  const model = process.env["SAILOR_LAB_MODEL"] || "claude-haiku-4-5";
  return async (system, messages) => {
    const ctrl = new AbortController(), t = setTimeout(() => ctrl.abort(), 20000);
    try {
      const r = await fetch("https://api.anthropic.com/v1/messages", { method: "POST", signal: ctrl.signal, headers: { "content-type": "application/json", "x-api-key": key, "anthropic-version": "2023-06-01" }, body: JSON.stringify({ model, max_tokens: 900, system, messages }) });
      if (!r.ok) throw new Error(`anthropic ${r.status}`);
      const j = (await r.json()) as { content?: { type: string; text?: string }[] };
      return (j.content ?? []).filter(c => c.type === "text").map(c => c.text ?? "").join("");
    } finally { clearTimeout(t); }
  };
}
