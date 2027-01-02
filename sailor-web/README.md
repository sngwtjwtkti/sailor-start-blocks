# sailor-web
Web chassis for Sailor games (Three.js). Lives outside `engine/` on purpose: Railway redeploys the worker on any `engine/**` change and the
release-hash policy would reject the new source. Move into `engine/library/shared` together with a release-policy migration.
- chassis/postfx.js — shared HDR bloom + ACES grade + sky dome + speed rush (SailorFX.create).
- games/monkey-road-rage — reference game (to become driving kit + data).
