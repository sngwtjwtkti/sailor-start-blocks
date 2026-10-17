"use strict";
// Pieces every genre module shares: theme schema, spec envelope, validation, base QA helpers.
const S = require("../spec.js");
const { check, SCHEMA, fixPalette, schemaParts } = S;
const { icon, id } = schemaParts;
const T = SCHEMA.properties.theme.properties;

const themeSchema = {
  type: "object", required: ["setting", "palette", "font", "hero"],
  properties: { setting: T.setting, font: T.font, hero: T.hero, palette: T.palette }
};
function envelope(gameSchema, grantTypes) {
  const iap = grantTypes.length ? { type: "array", maxItems: 3, items: { type: "object", required: ["id", "name", "description", "price", "grant"],
    properties: { id, name: { type: "string", maxLength: 20 }, description: { type: "string", maxLength: 40 }, price: { type: "string", maxLength: 8 }, icon,
      grant: { type: "object", required: ["type", "amount"], properties: { type: { type: "string", enum: grantTypes }, amount: { type: "integer", minimum: 1, maximum: 100000 } } } } } } : null;
  const monetization = { type: "object", properties: { rewardedAd: { type: "object", properties: { enabled: { type: "boolean" } } } } };
  if (iap) monetization.properties.iap = iap;
  return {
    type: "object", required: ["fit", "title", "theme", "sound", "monetization", "game"],
    properties: {
      fit: { type: "string", enum: ["direct", "adapted", "decline"], description: "direct: the idea fits this game type. adapted: the idea was another kind of game and you turned it into this type. decline: harmful or not a game." },
      fit_note: { type: "string", maxLength: 220, description: "Required when fit is adapted or decline. One plain sentence to the person." },
      title: { type: "string", minLength: 2, maxLength: 26 },
      theme: themeSchema,
      sound: { type: "object", required: ["enabled", "style"], properties: { enabled: { type: "boolean" }, style: { type: "string", enum: ["soft", "retro"] } } },
      customArt: S.SCHEMA.properties.customArt,
      monetization,
      game: gameSchema
    }
  };
}
// Schema check + envelope rules + palette repair. Returns { spec, errors, fixes }.
function prepareEnvelope(raw, gameId, genre, schema) {
  const spec = JSON.parse(JSON.stringify(raw));
  spec.id = gameId; spec.genre = genre;
  const errors = [];
  check(schema, spec, "spec", errors);
  if (errors.length) return { errors };
  if ((spec.fit === "adapted" || spec.fit === "decline") && !spec.fit_note) errors.push("fit_note is required when fit is " + spec.fit);
  spec.monetization.iap = spec.monetization.iap || [];
  const ids = new Set(); spec.monetization.iap.forEach(i => { if (ids.has(i.id)) errors.push("duplicate purchase id " + i.id); ids.add(i.id); });
  const fixes = fixPalette(spec.theme.palette);
  return { spec, errors, fixes };
}
const uniq = a => Array.from(new Set(a));
module.exports = { envelope, prepareEnvelope, uniq, icon, id, S };
