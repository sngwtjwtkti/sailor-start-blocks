import { describe, expect, it } from "vitest";
import { normalizePublisher, maskPublisher, widenCsp, SAILOR_CREATOR_SHARE } from "./ads";

describe("ads", () => {
  it("accepts Google publisher IDs only", () => {
    expect(normalizePublisher("pub-1234567890123456")).toBe("ca-pub-1234567890123456");
    expect(normalizePublisher("ca-pub-12")).toBeNull();
    expect(normalizePublisher("<script>")).toBeNull();
  });
  it("masks the stored ID", () => {
    expect(maskPublisher("ca-pub-1234567890123456")).toBe("ca-pub-••••3456");
  });
  it("creators keep 70% of Sailor Ads", () => {
    expect(SAILOR_CREATOR_SHARE).toBe(0.7);
  });
  it("opens the game CSP only for Google ads", () => {
    const html = '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; script-src \'unsafe-inline\'; frame-src \'none\'">';
    const out = widenCsp(html);
    expect(out).toContain("script-src 'unsafe-inline' https://pagead2.googlesyndication.com");
    expect(out).not.toContain("frame-src 'none'");
  });
});

import { adsTxt as _adsTxt, adsSimulator as _sim } from "@/lib/ads";
describe("ads.txt", () => {
  it("lists each Google publisher once with Google's certification id", () => {
    expect(_adsTxt(["ca-pub-1234567890123456", "ca-pub-1234567890123456"])).toBe("google.com, pub-1234567890123456, DIRECT, f08c47fec0942fa0\n");
  });
  it("appends partner lines and drops invalid publishers", () => {
    expect(_adsTxt(["bad"], "monetizemore.com, 123, DIRECT\n\n")).toBe("monetizemore.com, 123, DIRECT\n");
  });
  it("test ads honour the 90 second interstitial cooldown", () => {
    expect(_sim({ mode: "sailor", rewarded: true, interstitial: true })).toContain("90000");
  });
});
