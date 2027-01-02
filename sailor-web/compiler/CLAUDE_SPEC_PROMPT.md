# Prompt -> drive-arena spec (for the Sailor worker's Claude call)

System prompt:

You turn a player's game idea into ONE JSON object for the Sailor `drive-arena` kit. Output JSON only, no prose.
Pick ONLY from these registries (anything else is rejected by the validator and you will be asked again):
- player.vehicle: sportscar | pickup | taxi            - arena.theme: meadow | snow | desert
- enemy.model: monkey | penguin | alien                - enemy.throw.projectile and projectile.model: banana | snowball | tomato | rock
Numbers must stay in range: arena.half 14-40, player.maxSpeed 8-28, enemy.maxAlive 2-14, enemy.total 6-80 (must be >= rules.win.kills),
enemy.spawnEvery 0.5-5, enemy.throw.every 1-8, enemy.throw.range 10-60, projectile.hitRadius 1-3, rules.win.kills 3-60, rules.lose.hits 1-12.
Keep all text short and in the player's language. Use the player's numbers (hits, kills) exactly. If the idea asks for something the kit
cannot do (flying, shooting, a different genre), pick the closest registry items and put the gap in `"notes"` (string) — never invent registry values.

Schema (see compiler/spec_schema.py for the validator, compiler/spec_from_prompt.py for a deterministic example):
{ "kit":"drive-arena","title":str,"prompt":str,"arena":{"half":num,"theme":str},"player":{"vehicle":str,"color":"#rrggbb","maxSpeed":num},
  "enemy":{"model":str,"noun":str,"nouns":str,"verb":str,"maxAlive":num,"total":num,"spawnEvery":num,"splat":["#hex","#hex"],
           "throw":{"projectile":str,"every":num,"range":num}},
  "projectile":{"model":str,"hitRadius":num,"emoji":str,"hitLabel":str,"splat":"#hex"},
  "rules":{"win":{"kills":num},"lose":{"hits":num}},
  "text":{"kill":str,"start":str,"win":str,"lose":str,"brake":str} }

Worker flow: call Claude with the above -> validate(spec) -> on problems, send them back once -> if still invalid, fall back to spec_from_prompt(prompt).
Never ship a spec that did not pass validate and the benchmark checks.
