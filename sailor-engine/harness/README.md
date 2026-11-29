# Sailor game-programmer harness

The long-running agent loop that builds a game from a description. Pattern: an initializer writes the feature list once;
a coder takes ONE feature per session; a separate evaluator is the only role allowed to mark a feature passing.

Files per game (`games/<name>/`):
- `feature_list.json` every feature starts `"passes": false`. Only the evaluator flips it.
- `progress.md` handoff notes so a fresh session resumes without chat history.
- `scripts/*.luau` the game logic (sandboxed Luau; API in `API.md`).
- `tuning.json` every balance and feel number in one place (`feel::Tuning` fields plus game keys).
- `replays/*.json` recorded input traces; each feature adds one and the evaluator reruns all of them.

Session start (coder): read `progress.md`, `git log`, run `./run_checks.sh`, confirm green, pick the first failing feature, implement, run checks, commit, update `progress.md`.
Evaluator: runs `./run_checks.sh`, replays every trace, applies `feel_rules.json`, then sets `passes` and writes a one-paragraph verdict in `progress.md`.

Status: engine-side pieces (Luau host, replay, telemetry, feel primitives, tests) exist and are tested. The cloud workspace runner, frame/audio capture and the judge model are NOT built yet.
