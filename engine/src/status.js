"use strict";
const PHASES = ["Reading your game idea", "Designing your game", "Writing and refining your game", "Assembling your game and artwork", "Playtesting your game", "Reviewing your game and making improvements", "Preparing your playable game"];
function statusSentence(progress, note, seconds) {
  const phase = String(note || PHASES[progress] || PHASES[0]).replace(/[.…]+$/, "");
  return phase + "." + (seconds >= 3 ? " Still working on this step (" + seconds + "s)." : "");
}
module.exports = { statusSentence };