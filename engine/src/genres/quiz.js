"use strict";
const { envelope, prepareEnvelope } = require("./common.js");
const qa = require("./quiz-qa.js");
const GRANTS = ["lifelines"];
const gameSchema = {
  type: "object", required: ["topic", "questions", "roundSize", "secondsPerQuestion", "ranks"],
  properties: {
    topic: { type: "string", minLength: 3, maxLength: 44, description: "what the quiz is about, shown on the home screen" },
    questions: { type: "array", minItems: 20, maxItems: 40, items: { type: "object", required: ["q", "options", "answer"], properties: {
      q: { type: "string", minLength: 8, maxLength: 120 },
      options: { type: "array", minItems: 4, maxItems: 4, items: { type: "string", minLength: 1, maxLength: 44 } },
      answer: { type: "integer", minimum: 0, maximum: 3, description: "index of the correct option" },
      fact: { type: "string", maxLength: 140, description: "one interesting, verifiable sentence shown after answering" } } } },
    roundSize: { type: "integer", minimum: 8, maximum: 12 },
    secondsPerQuestion: { type: "integer", minimum: 10, maximum: 25 },
    ranks: { type: "array", minItems: 4, maxItems: 4, items: { type: "object", required: ["min", "title"], properties: { min: { type: "integer", minimum: 0, maximum: 100 }, title: { type: "string", minLength: 3, maxLength: 24 } } }, description: "four titles by percent correct, ascending; the first has min 0" }
  }
};
const schema = envelope(gameSchema, GRANTS);
const BAD = /\b(all|none|both)\s+of\s+the\s+above\b|\bboth\s+[a-d]\s+and\s+[a-d]\b/i;
function prepare(raw, gameId) {
  const base = prepareEnvelope(raw, gameId, "quiz", schema);
  if (!base.spec) return { ok: false, errors: base.errors };
  const spec = base.spec, g = spec.game, errs = base.errors;
  const seen = new Set();
  g.questions.forEach((q, i) => {
    const n = "question " + (i + 1);
    const opts = q.options.map(o => o.trim().toLowerCase());
    if (new Set(opts).size !== 4) errs.push(n + ": the four options must all be different");
    if (q.options.some(o => BAD.test(o))) errs.push(n + ": avoid 'all of the above' style options");
    const k = q.q.trim().toLowerCase(); if (seen.has(k)) errs.push(n + ": duplicate question"); seen.add(k);
    if (q.options.some(o => !o.trim())) errs.push(n + ": empty option");
  });
  // the longest-option tell: LLM-written quizzes often make the right answer the most detailed one
  const longest = g.questions.filter(q => { const L = q.options.map(o => o.length), m = Math.max(...L); return L.filter(x => x === m).length === 1 && q.options[q.answer].length === m; }).length;
  if (longest / g.questions.length > 0.5) errs.push("the correct answer is the single longest option in " + Math.round(100 * longest / g.questions.length) + "% of questions; make wrong options just as detailed");
  const mins = g.ranks.map(r => r.min);
  if (mins[0] !== 0 || mins.some((m, i) => i && m <= mins[i - 1])) errs.push("rank thresholds must start at 0 and go up");
  if (new Set(g.ranks.map(r => r.title.toLowerCase())).size !== 4) errs.push("rank titles must be different");
  if (g.roundSize > g.questions.length - 4) errs.push("need at least " + (g.roundSize + 4) + " questions for a round of " + g.roundSize);
  if (errs.length) return { ok: false, errors: errs };
  return { ok: true, spec, notes: { paletteFixes: base.fixes, questions: g.questions.length, longestAnswerTell: Math.round(100 * longest / g.questions.length) + "%" } };
}
const designerNotes = `GAME TYPE: trivia quiz. Rounds of ${"8 to 12"} questions drawn at random from your question bank, timer per question, streak bonus, one 50/50 lifeline, a rank title at the end.
- ACCURACY IS EVERYTHING. Every question must have exactly one correct answer that is a well-established fact. Never write a question you aren't sure about, and avoid facts that change over time (records, "latest", populations) unless you phrase them as of a fixed year. A wrong answer in a quiz ruins the game; Sailor runs an independent fact-check and rejects games with errors.
- Write 24 to 40 questions on the person's topic, mixing easy (about half), medium and a few hard. Questions are 120 characters or less; options 44 characters or less, similar length and style, all plausible. Never use "all of the above", "none of the above" or "both A and B". Spread the correct answer across all four option indexes.
- fact: one verifiable, interesting sentence (140 characters or less) shown after each answer. Leave it out if you aren't certain.
- ranks: four titles in the voice of the topic, by percent correct (0, then roughly 40, 70, 90). Make them fun, not generic.
- roundSize 10 and secondsPerQuestion 15 unless the topic suggests otherwise (harder topics get more seconds).
- theme.hero is the quiz mascot icon. In-app purchases (optional, at most 2): grant type "lifelines" gives extra 50/50 lifelines.
- If the topic is something where facts are contested, political or about real private people, steer to neutral, well-documented facts or decline.`;
module.exports = { id: "quiz", label: "Trivia quiz", blurb: "multiple-choice questions on a topic, timed rounds, streaks, ranks", schema, designerNotes, grantTypes: GRANTS, needsFactCheck: true,
  modules: ["genre/quiz@1.0.0", "quiz/question-bank@1.0.0", "quiz/round-timer-streak@1.0.0", "quiz/lifelines@1.0.0", "quiz/ranks-share@1.0.0"],
  prepare, qa: qa.runQA };
