# Checking the engine in a real browser

`npm i playwright-core`, Chrome at /usr/bin/google-chrome, and the player pages served on localhost:8123 with `assets/` beside them
(build: `cargo build --release --lib --target wasm32-unknown-unknown`, `wasm-bindgen --target web`, `web/build_player.py pkg game.json page.html`).

- `node check_shaders.js src/*.wgsl` compiles every shader with Chrome's own compiler. Chrome refuses things our native path accepts, so run this after every shader change.
  (gi, particles_draw and particles_sim are fragments of a longer shader and always report missing names on their own.)
- `node play.js "old_town.html#SAILOR_PACK=0;DEVICE=desktop" out.png 3 [Key]` plays a game for N frames on Chrome's software GPU, photographs the real canvas
  picture and lists graphics memory by texture. `SAILOR_PACK=0` because SwiftShader reads BC7 wrongly; real graphics cards are fine.
