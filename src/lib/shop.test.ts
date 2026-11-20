import { describe, expect, it } from "vitest";
import { validateCatalog, creatorEarningCents } from "@/lib/shop";

describe("shop catalog", () => {
  it("accepts plain items and builds ids from names", () => {
    const r = validateCatalog({ items: [{ name: "50 Gems", priceUsd: 0.99, kind: "repeat" }] });
    expect(r.ok && r.catalog.items[0]).toEqual({ id: "50_gems", name: "50 Gems", priceUsd: 0.99, kind: "repeat" });
  });
  it("rejects prices outside $0.50–$99.99", () => {
    expect(validateCatalog({ items: [{ name: "a", priceUsd: 0.1 }] }).ok).toBe(false);
    expect(validateCatalog({ items: [{ name: "a", priceUsd: 150 }] }).ok).toBe(false);
  });
  it("rejects duplicate items", () => {
    expect(validateCatalog({ items: [{ name: "Sword", priceUsd: 1 }, { name: "sword", priceUsd: 2 }] }).ok).toBe(false);
  });
  it("creator keeps 80% after card fees", () => {
    expect(creatorEarningCents(2.99)).toBe(Math.floor((299 - 39) * 0.8));
  });
});

import { playPurchaseValid } from "@/lib/play-billing.server";
describe("Google Play purchases", () => {
  it("counts only a completed purchase of the same item", () => {
    expect(playPurchaseValid({ purchaseState: 0, productId: "gems" }, "gems")).toBe(true);
    expect(playPurchaseValid({ purchaseState: 1, productId: "gems" }, "gems")).toBe(false);
    expect(playPurchaseValid({ purchaseState: 2, productId: "gems" }, "gems")).toBe(false);
    expect(playPurchaseValid({ purchaseState: 0, productId: "skin" }, "gems")).toBe(false);
    expect(playPurchaseValid(null, "gems")).toBe(false);
  });
});
