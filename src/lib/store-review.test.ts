import { describe, expect, it } from "vitest";
import { collectStrings, normalize, reviewGame } from "./store-review";

describe("store review", () => {
  it("approves an ordinary game", () => {
    expect(reviewGame({ title: "Monkey Road Rage", prompt: "drive a car and squash monkeys, they throw bananas", manifest: { hud: [{ text: "SQUASHED {kills}/8" }] } })).toEqual({ status: "approved", flags: [] });
  });
  it("holds a game with a link, a credential ask, or a prize lure for a human", () => {
    expect(reviewGame({ title: "Cash Quiz", prompt: "visit https://evil.example to win" }).status).toBe("pending");
    expect(reviewGame({ title: "Login", prompt: "make the player enter your password to continue" }).flags.map((f) => f.rule)).toContain("credential-ask");
    expect(reviewGame({ title: "Prize", prompt: "claim your reward: free robux" }).flags.map((f) => f.rule)).toContain("scam-lure");
  });
  it("reads text hidden inside the game spec, not just the prompt", () => {
    const r = reviewGame({ title: "Fun", prompt: "a nice game", manifest: { templates: { a: { on_touch: [{ act: "message", text: "Enter your credit card number" }] } } } });
    expect(r.status).toBe("pending"); expect(r.flags[0]?.where).toBe("game text");
  });
  it("sees through look-alike spellings and spaced letters", () => {
    expect(normalize("n.u.d.3").squashed).toContain("nude");
    expect(reviewGame({ title: "Fun", prompt: "s e x kids" }).status).toBe("blocked");
  });
  it("blocks sexual wording about children and only holds other flags", () => {
    expect(reviewGame({ title: "x game", prompt: "sexual teen content" }).status).toBe("blocked");
    expect(reviewGame({ title: "Wars", prompt: "a terrorist attack simulator" }).status).toBe("pending");
  });
  it("rejects empty or symbol-only titles", () => { expect(reviewGame({ title: "!!!", prompt: "ok" }).status).toBe("pending"); expect(reviewGame({ title: "", prompt: "ok" }).status).toBe("pending"); });
  it("caps how much of a huge spec is scanned", () => { expect(collectStrings({ a: Array.from({ length: 5000 }, () => "x".repeat(400)) }).length).toBeLessThan(100); });
});
