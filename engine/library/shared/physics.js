/* Sailor Studio physics: real rigid-body physics (Rapier, WASM) for Studio worlds.
   Inlined only when game code mentions Studio.physics. Claude places bodies and writes rules; never writes its own physics.
   const P = await Studio.physics(W, { gravity: -20 });
   const b = P.body(mesh, { type:'dynamic'|'fixed'|'kinematic', shape:'box'|'ball'|'capsule', size:[w,h,d] | radius, height, mass, bounce, friction, lockRotation, onHit(other) });
   b.impulse([x,y,z]) b.velocity([x,y,z]) / b.velocity() b.teleport([x,y,z]) b.move([x,y,z]) (kinematic) b.grounded() b.remove()
   P.ground({ size:60 }) P.ray(from, dir, max) -> { body, point, distance } | null */
(function (root) {
  "use strict";
  var S = root.Studio, R = root.RAPIER;
  if (!S || !R) return;
  var ready = null;
  function v3(a, d) { a = a || d || [0, 0, 0]; return { x: +a[0] || 0, y: +a[1] || 0, z: +a[2] || 0 }; }
  function size(obj, o) {
    if (o.size != null) return Array.isArray(o.size) ? o.size : [o.size, o.size, o.size];
    var b = new S.THREE.Box3().setFromObject(obj), s = new S.THREE.Vector3(); b.getSize(s);
    return [Math.max(s.x, .05), Math.max(s.y, .05), Math.max(s.z, .05)];
  }
  function physics(W, opt) {
    opt = opt || {};
    if (!ready) ready = R.init();
    return ready.then(function () {
      var world = new R.World({ x: 0, y: opt.gravity == null ? -20 : opt.gravity, z: 0 }), events = new R.EventQueue(true);
      var bodies = new Map(), acc = 0, STEP = 1 / 60;
      world.timestep = STEP;
      var P = { world: world, RAPIER: R, bodies: bodies };
      P.body = function (obj, o) {
        o = o || {}; var type = o.type || "dynamic", p = obj.position, q = obj.quaternion;
        var desc = type === "fixed" ? R.RigidBodyDesc.fixed() : type === "kinematic" ? R.RigidBodyDesc.kinematicPositionBased() : R.RigidBodyDesc.dynamic();
        desc.setTranslation(p.x, p.y, p.z).setRotation({ x: q.x, y: q.y, z: q.z, w: q.w });
        if (o.lockRotation) desc.lockRotations();
        if (o.damping != null) desc.setLinearDamping(o.damping);
        var rb = world.createRigidBody(desc), sh = o.shape || "box", sz = size(obj, o), cd;
        if (sh === "ball") cd = R.ColliderDesc.ball(o.radius || sz[0] / 2);
        else if (sh === "capsule") { var r = o.radius || Math.min(sz[0], sz[2]) / 2, h = o.height || sz[1]; cd = R.ColliderDesc.capsule(Math.max(.01, h / 2 - r), r); }
        else cd = R.ColliderDesc.cuboid(sz[0] / 2, sz[1] / 2, sz[2] / 2);
        if (o.offset) { var of = v3(o.offset); cd.setTranslation(of.x, of.y, of.z); }
        cd.setRestitution(o.bounce == null ? .1 : o.bounce).setFriction(o.friction == null ? .7 : o.friction);
        if (o.mass) cd.setMass(o.mass);
        if (o.sensor) cd.setSensor(true);
        cd.setActiveEvents(R.ActiveEvents.COLLISION_EVENTS);
        var col = world.createCollider(cd, rb);
        var b = { node: obj, rb: rb, collider: col, type: type, o: o,
          impulse: function (a) { rb.applyImpulse(v3(a), true); return b; },
          velocity: function (a) { if (!a) { var l = rb.linvel(); return [l.x, l.y, l.z]; } rb.setLinvel(v3(a), true); return b; },
          teleport: function (a) { rb.setTranslation(v3(a), true); rb.setLinvel({ x: 0, y: 0, z: 0 }, true); return b; },
          move: function (a) { rb.setNextKinematicTranslation(v3(a)); return b; },
          grounded: function () { var t = rb.translation(), hit = world.castRay(new R.Ray({ x: t.x, y: t.y, z: t.z }, { x: 0, y: -1, z: 0 }), sz[1] / 2 + .08, true, undefined, undefined, col); return !!hit; },
          remove: function () { bodies.delete(col.handle); world.removeRigidBody(rb); } };
        bodies.set(col.handle, b); return b;
      };
      P.ground = function (o) { o = o || {}; var s = o.size || W.size || 60, g = new S.THREE.Object3D(); g.position.set(0, -.5, 0); return P.body(g, { type: "fixed", size: [s, 1, s], friction: o.friction }); };
      P.ray = function (from, dir, max) {
        var f = v3(from), d = v3(dir), l = Math.hypot(d.x, d.y, d.z) || 1; d.x /= l; d.y /= l; d.z /= l;
        var h = world.castRay(new R.Ray(f, d), max || 100, true); if (!h) return null;
        return { body: bodies.get(h.collider.handle) || null, distance: h.timeOfImpact, point: [f.x + d.x * h.timeOfImpact, f.y + d.y * h.timeOfImpact, f.z + d.z * h.timeOfImpact] };
      };
      // fixed 60 Hz steps for stable stacking, then sync meshes
      W.updaters.push(function (dt) {
        acc = Math.min(acc + dt, STEP * 5);
        while (acc >= STEP) {
          world.step(events); acc -= STEP;
          events.drainCollisionEvents(function (h1, h2, started) {
            if (!started) return; var a = bodies.get(h1), c = bodies.get(h2);
            if (a && a.o.onHit) a.o.onHit(c || null); if (c && c.o.onHit) c.o.onHit(a || null);
          });
        }
        bodies.forEach(function (b) { if (b.type === "fixed") return; var t = b.rb.translation(), r = b.rb.rotation(); b.node.position.set(t.x, t.y, t.z); if (!b.o.lockRotation) b.node.quaternion.set(r.x, r.y, r.z, r.w); });
      });
      W.physics = P; return P;
    });
  }
  S.physics = physics;
})(typeof window !== "undefined" ? window : this);
