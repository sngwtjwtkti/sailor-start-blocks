# Sailor Luau API (v0)

Hooks a script may define (all optional): `on_start(s)`, `on_tick(s)`, `on_event(s, name)`.
`s` is a read-only snapshot: `tick x y z score health stamina dt`.
Event names: `PickedUp ZoneEntered Caught GuardAlert Jumped Footstep`.

Commands (queued, applied after the hook returns):
- `sailor.spawn_pickup(x, y, z, value)`
- `sailor.shake(amount)` adds camera trauma (capped by the engine)
- `sailor.hitstop(frames)` freeze frames, max 12
- `sailor.heal(amount)`
- `sailor.emit(channel, cause, name)` telemetry; channel is `motion`, `sound`, `visual` or `ui`
- `sailor.rand()` seeded, replay-safe float in [0,1). Never use any other randomness.
- `sailor.log(text)`

Sandbox: no io, os, require, load. Each hook has an instruction budget (50,000); exceeding it aborts that hook and records an error, the game continues.
