import { reviewGame, type ReviewFlag, type ReviewStatus } from "@/lib/store-review";

type Admin = { rpc: (fn: never, args?: never) => PromiseLike<{ data: unknown; error: unknown }>; from: (t: string) => never; storage: { from: (b: string) => { createSignedUrls: (p: string[], s: number) => PromiseLike<{ data: { path: string | null; signedUrl: string }[] | null }> } } };
type Row = { thumbnail_path?: string | null; owner_id?: string; creator_id?: string; id?: string; [k: string]: unknown };

/** Adds a one-hour signed `thumb` URL to store rows. Thumbnails live in the private bucket; only approved public games reach here. */
export async function withThumbnails(admin: unknown, rows: Row[]): Promise<(Row & { thumb: string | null })[]> {
  const a = admin as Admin; const owned = rows.filter((r) => r.thumbnail_path && r.creator_id && r.id && r.thumbnail_path.startsWith(`${r.creator_id}/${r.id}/`));
  const urls = new Map<string, string>();
  if (owned.length) { const s = await a.storage.from("game-builds").createSignedUrls(owned.map((r) => r.thumbnail_path as string), 3600); for (const x of s.data ?? []) if (x.path && x.signedUrl) urls.set(x.path, x.signedUrl); }
  return rows.map((r) => ({ ...r, thumb: r.thumbnail_path ? urls.get(r.thumbnail_path) ?? null : null }));
}

/** The publish hook: review a just-published game the caller owns. Never overrides a block, or a hold that player reports caused. */
export async function runReview(admin: unknown, game: string, owner: string): Promise<{ status: ReviewStatus; flags: ReviewFlag[]; error?: undefined } | { error: string; code: 404 | 403 | 500 }> {
  const a = admin as { from: (t: string) => any; rpc: Admin["rpc"] };
  const { data: g } = await a.from("games").select("id,owner_id,title,prompt,manifest,is_public,review_status,review_flags").eq("id", game).maybeSingle();
  if (!g) return { error: "Game not found", code: 404 };
  if (g.owner_id !== owner) return { error: "Not your game", code: 403 };
  const held = Array.isArray(g.review_flags) && g.review_flags.some((f: { source?: string }) => f?.source === "reports");
  if (g.review_status === "blocked" || held || !g.is_public) return { status: g.review_status as ReviewStatus, flags: (g.review_flags ?? []) as ReviewFlag[] };
  const { data: v } = await a.from("game_versions").select("manifest").eq("game_id", game).order("version", { ascending: false }).limit(1).maybeSingle();
  const r = reviewGame({ title: g.title, prompt: g.prompt, manifest: [g.manifest, v?.manifest] });
  const res = await a.rpc("store_apply_review" as never, { _game: game, _status: r.status, _flags: r.flags } as never);
  if (res.error) return { error: "Could not save the review", code: 500 };
  return r;
}
