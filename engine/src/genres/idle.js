"use strict";
// Idle tycoon wrapped in the same contract as every other genre.
const S = require("../spec.js");
const { runQA } = require("../qa.js");

const designerNotes = `GAME TYPE: idle tycoon (clicker). Tap the hero to earn, buy generators that earn on their own, buy upgrades, prestige, offline earnings.
- The idea is unmistakably the person's. Names, currency, generators, upgrades and colors all come from their world.
- The progression tells a story from humble to grand: the first generator is small and cozy, the last one is a spectacle.
- Generator names are 18 characters or less, upgrade names 22 or less, descriptions 44 or less and they state the exact effect ("Rowboats earn 2× more", "Taps earn twice as much").
- Tutorial lines are 2 to 4 short imperative steps in this order: how to tap the main picture, buy the first generator, a line that it earns on its own, a pointer to Upgrades.
- Pick theme.hero, generator icons and the currency icon from the icon kit. Different generators should use different icons whenever possible.
- Palette: bg light and airy, surface near-white, ink very dark, accent saturated for buy buttons, art1/art2/art3 the illustration colors, scene the ground or water band under the hero.
Economy (Sailor re-checks and rebalances numbers, but start close): 5 or 6 generators. Reference curve: baseCost 15, 110, 1200, 13000, 140000, 1600000; baseRate 1.25, 5, 30, 186, 1170, 8000; costGrowth 1.15. tap.base 1 and tap.rateShare 0.02. Include 6 to 10 upgrades: at least two tap upgrades, one or two "all" upgrades, and per-generator upgrades with requires {generator, count: 5}. Multipliers 2 or 3. Prestige on for most games with a themed name ("Set sail again", "Open a new restaurant"). Offline earnings on (8 hours, 0.5). Daily reward on. 4 or 5 milestones with themed messages (Sailor sets the coin amounts).
Monetization: rewardedAd enabled. At most 2 in-app purchases, $0.99 to $4.99, that give coins or a boost. Never pay-to-win walls.`;

module.exports = {
  id: "idle", label: "Idle tycoon", blurb: "tap to earn, buy generators and upgrades, prestige, offline earnings, growing a business or empire",
  schema: S.SCHEMA, designerNotes, grantTypes: ["coins", "boostMinutes"], needsFactCheck: false,
  modules: ["genre/idle-tycoon@1.0.0", "core/game-loop@1.0.0", "economy/generators@1.0.0", "economy/upgrades@1.0.0", "economy/prestige@1.0.0",
    "economy/offline-earnings@1.0.0", "engagement/daily-reward@1.0.0", "engagement/milestones@1.0.0", "engagement/tutorial-coach@1.0.0", "fx/juice@1.0.0"],
  prepare: (raw, id) => { const p = S.prepare(raw, id); if (p.ok) p.spec.genre = "idle"; return p; },
  qa: runQA
};
