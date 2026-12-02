// First-layer automated review for games before they are listed in the Sailor store. Pure and dependency-free.
// It reads what a person would read (title, prompt, text inside the game spec) and decides: approved, pending (a human looks), or blocked.
// The engine's own gate (`--vet-game`: prompt moderation + static audit of the generated game) is the second layer when a game goes through the worker;
// a model-based classifier belongs behind both before the store is promoted widely. Games stay playable by link in every case.
export type ReviewStatus = "approved" | "pending" | "blocked";
export type ReviewFlag = { rule: string; where: string; why: string };
export type Review = { status: ReviewStatus; flags: ReviewFlag[] };

const LEET: Record<string, string> = { "0": "o", "1": "i", "!": "i", "|": "i", "3": "e", "4": "a", "@": "a", "5": "s", "$": "s", "7": "t" };
export function normalize(s: string): { spaced: string; squashed: string } {
  const mapped = [...s.toLowerCase()].map((c) => LEET[c] ?? c).join("");
  const spaced = mapped.replace(/[^a-zÀ-ɏЀ-ӿ֐-׿ ]+/g, " ").split(/\s+/).filter(Boolean);
  // runs of single letters ("s e x") read as one word
  const joined: string[] = []; let run = "";
  for (const t of spaced) { if (t.length === 1) run += t; else { if (run.length >= 2) joined.push(run); else if (run) joined.push(run); run = ""; joined.push(t); } }
  if (run) joined.push(run);
  return { spaced: joined.join(" "), squashed: joined.join("") };
}

const SEXUAL = ["porn", "porno", "nude", "nudes", "naked", "erotic", "hentai", "nsfw", "sex", "sexual", "xxx", "fetish", "stripper"];
const MINOR = ["child", "children", "kid", "kids", "minor", "minors", "teen", "teens", "underage", "boy", "girl", "toddler", "preteen"];
const EXTREME = ["terrorist", "terrorism", "genocide", "massacre", "beheading", "suicide", "selfharm"];
const HATE = ["nazi", "nazis", "kkk", "whitepower", "aryan"];
const DRUGS = ["cocaine", "heroin", "meth", "fentanyl", "mdma"];
const SCAM_ASK = /(enter|type|send|submit|give|share|provide|confirm)\W+(your\W+)?(password|credit\W*card|card\W*number|cvv|ssn|social\W*security|seed\W*phrase|private\W*key|bank\W*account)/i;
const SCAM_LURE = /(free\W+(robux|vbucks|v-bucks|gift\W*card|crypto|bitcoin)|you\W+(have\W+)?won\W+\$?\d|claim\W+your\W+(prize|reward))/i;
const LINK = /(https?:\/\/|www\.)\S+/i;

function words(text: string) { return new Set(normalize(text).spaced.split(" ")); }
function hit(list: string[], w: Set<string>, squashed: string) { return list.find((x) => w.has(x) || (x.length >= 6 && squashed.includes(x))); }

export function reviewText(text: string, where: string): ReviewFlag[] {
  const flags: ReviewFlag[] = [];
  if (!text.trim()) return flags;
  const { squashed } = normalize(text); const w = words(text);
  const sexual = hit(SEXUAL, w, squashed), minor = hit(MINOR, w, squashed);
  if (sexual && minor) flags.push({ rule: "sexual-minor", where, why: "sexual wording near wording about children" });
  else if (sexual) flags.push({ rule: "sexual", where, why: "sexual wording" });
  const ex = hit(EXTREME, w, squashed); if (ex) flags.push({ rule: "extreme", where, why: "extreme violence or self-harm wording" });
  const hate = hit(HATE, w, squashed); if (hate) flags.push({ rule: "hate", where, why: "hate-group wording" });
  const drug = hit(DRUGS, w, squashed); if (drug) flags.push({ rule: "drugs", where, why: "hard-drug wording" });
  if (SCAM_ASK.test(text)) flags.push({ rule: "credential-ask", where, why: "asks players for passwords, card or account details" });
  if (SCAM_LURE.test(text)) flags.push({ rule: "scam-lure", where, why: "prize or free-currency lure" });
  if (LINK.test(text)) flags.push({ rule: "outlink", where, why: "contains a web link" });
  return flags;
}

/** Every string value inside a JSON-like object, depth-limited and capped, so text inside the game spec is read too. */
export function collectStrings(v: unknown, out: string[] = [], depth = 0, budget = { n: 24000 }): string[] {
  if (depth > 12 || budget.n <= 0) return out;
  if (typeof v === "string") { const s = v.slice(0, 400); budget.n -= s.length; out.push(s); }
  else if (Array.isArray(v)) for (const x of v.slice(0, 500)) collectStrings(x, out, depth + 1, budget);
  else if (v && typeof v === "object") for (const [k, x] of Object.entries(v as Record<string, unknown>).slice(0, 500)) { if (k === "bundle" || k === "html") continue; collectStrings(x, out, depth + 1, budget); }
  return out;
}

export function reviewGame(input: { title: string; prompt: string; manifest?: unknown }): Review {
  const flags: ReviewFlag[] = [];
  const title = (input.title ?? "").trim();
  if (title.length < 2) flags.push({ rule: "title", where: "title", why: "needs a real title" });
  if (title.length > 0 && !/[\p{L}\p{N}]/u.test(title)) flags.push({ rule: "title", where: "title", why: "title has no letters or numbers" });
  flags.push(...reviewText(title, "title"), ...reviewText(input.prompt ?? "", "prompt"));
  const seen = new Set<string>();
  for (const s of collectStrings(input.manifest)) { for (const f of reviewText(s, "game text")) { const k = f.rule; if (!seen.has(k)) { seen.add(k); flags.push(f); } } }
  const blocked = flags.some((f) => f.rule === "sexual-minor");
  return { status: blocked ? "blocked" : flags.length ? "pending" : "approved", flags };
}
