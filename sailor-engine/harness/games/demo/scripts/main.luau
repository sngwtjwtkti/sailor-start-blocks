-- Demo game script: one bonus coin near the player a moment after start, dust on jumps, heal on pickup.
local spawned = false
function on_tick(s)
  if s.tick == 10 and not spawned then
    spawned = true
    sailor.spawn_pickup(s.x + 2, 0.5, s.z, 10)
  end
end
function on_event(s, e)
  if e == "Jumped" then sailor.emit("visual", "jump", "dust_puff") end
  if e == "PickedUp" then sailor.heal(5) end
end
