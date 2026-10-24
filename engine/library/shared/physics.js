/* Sailor Studio physics: real rigid-body physics (Rapier, WASM) for Studio worlds.
   Inlined only when game code mentions Studio.physics. Claude places bodies and writes rules; never writes its own physics.
   const P = await Studio.physics(W, { gravity: -20 });
   BODIES  P.body(mesh, { type:'dynamic'|'fixed'|'kinematic', shape:'box'|'ball'|'capsule'|'cylinder'|'cone'|'convex'|'mesh', size, radius, height,
             mass, bounce, friction, damping, angularDamping, gravityScale, ccd, lockRotation, sensor, group, onHit(other, {speed}), onEnter(other), onExit(other), impactSfx })
           b.impulse b.impulseAt(v, point) b.force b.torque b.spin([x,y,z]) b.velocity b.teleport b.move b.rotate(q|[x,y,z]deg) b.grounded b.sleep b.wake b.position b.speed b.remove
   SPAWN   P.spawn('box'|'crate'|'ball'|'barrel'|'plank'|'domino'|'pillar', pos, { size, color, mass, ... }) -> body with a styled mesh
           P.tower(pos, { rows, cols, kind }) P.pyramid(pos, { rows }) P.dominoes(from, to, { count }) P.wall(pos, { w, h }) P.chain(from, { links })
   JOINTS  P.joint(a, b, { type:'fixed'|'ball'|'hinge'|'slider'|'rope'|'spring', anchorA, anchorB, axis, limits:[min,max], length, stiffness, damping, motor:{ speed, force } })
   ACTORS  P.character(mesh, { radius, height, speed, jump, step, slope }) -> c.update(dt, inputXZ, wantJump) c.grounded
           P.vehicle(chassisMesh, { wheels:[[x,y,z]...], radius, suspension, wheelMeshes }) -> v.drive(throttle, steer, brake) v.speed()
           P.ragdoll(pos, { scale, color }) -> { parts, head, torso, impulse(v) }
   FORCES  P.explode(pos, { radius, force, up }) P.shatter(mesh, { pieces, force }) P.breakable(body, { threshold, pieces })
           P.water({ y, density, drag }) P.wind([x,y,z]) P.attractor(pos, { strength, radius })
   QUERY   P.ground({ size }) P.ray(from, dir, max) P.overlap(pos, radius) P.gravity([x,y,z]) P.pause(on) P.slowmo(scale) */
(function (root) {
  "use strict";
  var S = root.Studio, R = root.RAPIER;
  if (!S || !R) return;
  var T = S.THREE, ready = null, D2R = Math.PI / 180;
  function v3(a, d) { a = a || d || [0, 0, 0]; if (a.isVector3) return { x: a.x, y: a.y, z: a.z }; return { x: +a[0] || 0, y: +a[1] || 0, z: +a[2] || 0 }; }
  function size(obj, o) {
    if (o.size != null) return Array.isArray(o.size) ? o.size : [o.size, o.size, o.size];
    var b = new T.Box3().setFromObject(obj), s = new T.Vector3(); b.getSize(s);
    if (!isFinite(s.x)) return [1, 1, 1];
    return [Math.max(s.x, .05), Math.max(s.y, .05), Math.max(s.z, .05)];
  }
  // world-space vertices / indices of every mesh under obj, relative to obj (for convex hulls and trimeshes)
  function geometryOf(obj) {
    var verts = [], idx = [], inv = new T.Matrix4(); obj.updateMatrixWorld(true); inv.copy(obj.matrixWorld).invert();
    var m = new T.Matrix4(), v = new T.Vector3();
    obj.traverse(function (o) {
      if (!o.isMesh || o.userData.isHull || !o.geometry || !o.geometry.attributes.position) return;
      var p = o.geometry.attributes.position, base = verts.length / 3; m.multiplyMatrices(inv, o.matrixWorld);
      for (var i = 0; i < p.count; i++) { v.fromBufferAttribute(p, i).applyMatrix4(m); verts.push(v.x, v.y, v.z); }
      var ix = o.geometry.index; if (ix) for (var j = 0; j < ix.count; j++) idx.push(base + ix.getX(j)); else for (var k = 0; k < p.count; k++) idx.push(base + k);
    });
    return { verts: new Float32Array(verts), idx: new Uint32Array(idx) };
  }
  var MATS = {};
  function mat(color, rough) { var k = color + rough; return MATS[k] || (MATS[k] = new T.MeshStandardMaterial({ color: color, roughness: rough == null ? .7 : rough })); }
  function rounded(w, h, d) { var g = new T.BoxGeometry(w, h, d, 2, 2, 2), p = g.attributes.position, v = new T.Vector3(), r = Math.min(w, h, d) * .12;
    for (var i = 0; i < p.count; i++) { v.fromBufferAttribute(p, i); var ax = Math.abs(v.x) - (w / 2 - r), ay = Math.abs(v.y) - (h / 2 - r), az = Math.abs(v.z) - (d / 2 - r);
      if (ax > 0 && ay > 0 && az > 0) { var n = new T.Vector3(ax, ay, az).normalize().multiplyScalar(r); v.set(Math.sign(v.x) * (w / 2 - r + n.x), Math.sign(v.y) * (h / 2 - r + n.y), Math.sign(v.z) * (d / 2 - r + n.z)); p.setXYZ(i, v.x, v.y, v.z); } }
    g.computeVertexNormals(); return g; }

  function physics(W, opt) {
    opt = opt || {};
    if (!ready) ready = R.init();
    return ready.then(function () {
      var world = new R.World({ x: 0, y: opt.gravity == null ? -20 : opt.gravity, z: 0 }), events = new R.EventQueue(true);
      var bodies = new Map(), acc = 0, STEP = 1 / 60, fields = [], vehicles = [], chars = [], paused = false, timeScale = 1, F = root.Feel;
      world.timestep = STEP;
      var P = { world: world, RAPIER: R, bodies: bodies, W: W };

      P.body = function (obj, o) {
        o = o || {}; var type = o.type || "dynamic"; obj.updateMatrixWorld(true);
        var p = new T.Vector3(), q = new T.Quaternion(); obj.getWorldPosition(p); obj.getWorldQuaternion(q);
        var desc = type === "fixed" ? R.RigidBodyDesc.fixed() : type === "kinematic" ? R.RigidBodyDesc.kinematicPositionBased() : R.RigidBodyDesc.dynamic();
        desc.setTranslation(p.x, p.y, p.z).setRotation({ x: q.x, y: q.y, z: q.z, w: q.w });
        if (o.lockRotation) desc.lockRotations();
        if (o.damping != null) desc.setLinearDamping(o.damping);
        if (o.angularDamping != null) desc.setAngularDamping(o.angularDamping);
        if (o.gravityScale != null) desc.setGravityScale(o.gravityScale);
        if (o.ccd) desc.setCcdEnabled(true);
        var rb = world.createRigidBody(desc), sh = o.shape || "box", sz = size(obj, o), cd;
        if (sh === "ball") cd = R.ColliderDesc.ball(o.radius || sz[0] / 2);
        else if (sh === "capsule") { var r = o.radius || Math.min(sz[0], sz[2]) / 2, h = o.height || sz[1]; cd = R.ColliderDesc.capsule(Math.max(.01, h / 2 - r), r); }
        else if (sh === "cylinder") cd = R.ColliderDesc.cylinder((o.height || sz[1]) / 2, o.radius || Math.min(sz[0], sz[2]) / 2);
        else if (sh === "cone") cd = R.ColliderDesc.cone((o.height || sz[1]) / 2, o.radius || Math.min(sz[0], sz[2]) / 2);
        else if (sh === "convex" || sh === "mesh") { var gm = geometryOf(obj); cd = sh === "mesh" && type !== "dynamic" ? R.ColliderDesc.trimesh(gm.verts, gm.idx) : R.ColliderDesc.convexHull(gm.verts); if (!cd) cd = R.ColliderDesc.cuboid(sz[0] / 2, sz[1] / 2, sz[2] / 2); }
        else cd = R.ColliderDesc.cuboid(sz[0] / 2, sz[1] / 2, sz[2] / 2);
        if (o.offset) { var of = v3(o.offset); cd.setTranslation(of.x, of.y, of.z); }
        cd.setRestitution(o.bounce == null ? .1 : o.bounce).setFriction(o.friction == null ? .7 : o.friction);
        if (o.mass) cd.setMass(o.mass);
        if (o.sensor) cd.setSensor(true);
        if (o.group != null) { var gi = Math.max(0, Math.min(15, o.group | 0)), mask = o.collidesWith == null ? 0xffff : o.collidesWith.reduce(function (a, g) { return a | (1 << g); }, 0); cd.setCollisionGroups(((1 << gi) << 16) | mask); }
        cd.setActiveEvents(R.ActiveEvents.COLLISION_EVENTS);
        var col = world.createCollider(cd, rb);
        if (obj.parent && obj.parent !== W.scene) { W.scene.attach(obj); }
        var b = { node: obj, rb: rb, collider: col, type: type, o: o, size: sz, alive: true,
          impulse: function (a) { rb.applyImpulse(v3(a), true); return b; },
          impulseAt: function (a, pt) { rb.applyImpulseAtPoint(v3(a), v3(pt), true); return b; },
          force: function (a) { rb.addForce(v3(a), true); return b; },
          torque: function (a) { rb.applyTorqueImpulse(v3(a), true); return b; },
          spin: function (a) { if (!a) { var w = rb.angvel(); return [w.x, w.y, w.z]; } rb.setAngvel(v3(a), true); return b; },
          velocity: function (a) { if (!a) { var l = rb.linvel(); return [l.x, l.y, l.z]; } rb.setLinvel(v3(a), true); return b; },
          speed: function () { var l = rb.linvel(); return Math.hypot(l.x, l.y, l.z); },
          position: function () { var t = rb.translation(); return [t.x, t.y, t.z]; },
          teleport: function (a) { rb.setTranslation(v3(a), true); rb.setLinvel({ x: 0, y: 0, z: 0 }, true); rb.setAngvel({ x: 0, y: 0, z: 0 }, true); return b; },
          move: function (a) { rb.setNextKinematicTranslation(v3(a)); return b; },
          rotate: function (a) { var qq = Array.isArray(a) ? new T.Quaternion().setFromEuler(new T.Euler(a[0] * D2R, a[1] * D2R, a[2] * D2R)) : a; if (type === "kinematic") rb.setNextKinematicRotation(qq); else rb.setRotation(qq, true); return b; },
          sleep: function () { rb.sleep(); return b; }, wake: function () { rb.wakeUp(); return b; },
          grounded: function () { var t = rb.translation(), hit = world.castRay(new R.Ray({ x: t.x, y: t.y, z: t.z }, { x: 0, y: -1, z: 0 }), sz[1] / 2 + .08, true, undefined, undefined, col); return !!hit; },
          remove: function (keepMesh) { if (!b.alive) return; b.alive = false; bodies.delete(col.handle); world.removeRigidBody(rb); if (!keepMesh && obj.parent) obj.parent.remove(obj); } };
        bodies.set(col.handle, b); return b;
      };

      /* ---------- ready-made physics props ---------- */
      var KINDS = {
        box: { size: [1, 1, 1], color: "#e9a35b" }, crate: { size: [1.2, 1.2, 1.2], color: "#c58a4e", mass: 2 }, ball: { radius: .5, color: "#ff6b5b", shape: "ball", bounce: .6 },
        barrel: { radius: .45, height: 1.1, color: "#9a5b34", shape: "cylinder" }, plank: { size: [3, .2, .5], color: "#d6a76b" },
        domino: { size: [.2, 1.4, .7], color: "#f4efe6", friction: .4 }, pillar: { size: [.6, 3, .6], color: "#c9c3b8" }, brick: { size: [1, .5, .5], color: "#c4583e" }
      };
      P.spawn = function (kind, pos, o) {
        var k = Object.assign({}, KINDS[kind] || KINDS.box, o || {}), m;
        if (k.mesh) m = k.mesh;
        else if (k.shape === "ball") m = new T.Mesh(new T.SphereGeometry(k.radius, 24, 16), mat(k.color, .45));
        else if (k.shape === "cylinder") m = new T.Mesh(new T.CylinderGeometry(k.radius, k.radius, k.height, 20), mat(k.color, .6));
        else { var s = Array.isArray(k.size) ? k.size : [k.size, k.size, k.size]; k.size = s; m = new T.Mesh(rounded(s[0], s[1], s[2]), mat(k.color, .75)); }
        m.castShadow = m.receiveShadow = true; var p = v3(pos); m.position.set(p.x, p.y, p.z); if (k.rot) m.rotation.set(k.rot[0] * D2R, k.rot[1] * D2R, k.rot[2] * D2R); W.scene.add(m);
        var b = P.body(m, k); b.kind = kind; return b;
      };
      P.tower = function (pos, o) { o = o || {}; var p = v3(pos), rows = o.rows || 6, cols = o.cols || 2, k = KINDS[o.kind || "crate"], s = (k.size || [1, 1, 1])[0], out = [];
        for (var y = 0; y < rows; y++) for (var x = 0; x < cols; x++) out.push(P.spawn(o.kind || "crate", [p.x + (x - (cols - 1) / 2) * s * 1.02, p.y + s / 2 + y * s * 1.001, p.z], o.opts));
        return out; };
      P.pyramid = function (pos, o) { o = o || {}; var p = v3(pos), rows = o.rows || 5, k = KINDS[o.kind || "box"], s = (k.size || [1, 1, 1])[0], out = [];
        for (var y = 0; y < rows; y++) for (var x = 0; x < rows - y; x++) out.push(P.spawn(o.kind || "box", [p.x + (x - (rows - y - 1) / 2) * s * 1.02, p.y + s / 2 + y * s, p.z], o.opts));
        return out; };
      P.wall = function (pos, o) { o = o || {}; var p = v3(pos), w = o.w || 6, h = o.h || 4, out = [];
        for (var y = 0; y < h; y++) for (var x = 0; x < w; x++) out.push(P.spawn("brick", [p.x + (x - (w - 1) / 2 + (y % 2) * .5) * 1.01, p.y + .25 + y * .5, p.z], o.opts));
        return out; };
      P.dominoes = function (from, to, o) { o = o || {}; var a = v3(from), c = v3(to), n = o.count || 12, out = [], yaw = Math.atan2(c.x - a.x, c.z - a.z) / D2R;
        for (var i = 0; i < n; i++) { var t = n === 1 ? 0 : i / (n - 1); out.push(P.spawn("domino", [a.x + (c.x - a.x) * t, .7, a.z + (c.z - a.z) * t], Object.assign({ rot: [0, yaw + 90, 0] }, o.opts))); }
        return out; };
      P.chain = function (from, o) { o = o || {}; var p = v3(from), n = o.links || 8, len = o.linkLength || .5, prev = null, out = [];
        var anchor = P.spawn("box", [p.x, p.y, p.z], { size: [.3, .3, .3], type: "fixed", color: "#555" }); prev = anchor;
        for (var i = 1; i <= n; i++) { var l = P.spawn("box", [p.x, p.y - i * len, p.z], { size: [.16, len * .9, .16], color: o.color || "#8a8f99", mass: .3 }); P.joint(prev, l, { type: "ball", anchorA: [0, -(i === 1 ? .15 : len / 2), 0], anchorB: [0, len / 2, 0] }); out.push(l); prev = l; }
        out.anchor = anchor; out.end = prev; return out; };

      /* ---------- joints ---------- */
      P.joint = function (a, c, o) {
        o = o || {}; var A = v3(o.anchorA), B = v3(o.anchorB), ax = v3(o.axis, [0, 1, 0]), t = o.type || "ball", jd;
        if (t === "fixed") jd = R.JointData.fixed(A, { x: 0, y: 0, z: 0, w: 1 }, B, { x: 0, y: 0, z: 0, w: 1 });
        else if (t === "hinge") jd = R.JointData.revolute(A, B, ax);
        else if (t === "slider") jd = R.JointData.prismatic(A, B, ax);
        else if (t === "rope") jd = R.JointData.rope(o.length || 2, A, B);
        else if (t === "spring") jd = R.JointData.spring(o.length || 1, o.stiffness || 40, o.damping || 2, A, B);
        else jd = R.JointData.spherical(A, B);
        if (o.limits && (t === "hinge" || t === "slider")) { jd.limitsEnabled = true; jd.limits = t === "hinge" ? [o.limits[0] * D2R, o.limits[1] * D2R] : o.limits; }
        var j = world.createImpulseJoint(jd, a.rb, c.rb, true);
        if (o.motor && j.configureMotorVelocity) j.configureMotorVelocity(o.motor.speed || 0, o.motor.force || 10);
        return { joint: j, motor: function (speed, force) { if (j.configureMotorVelocity) j.configureMotorVelocity(speed, force || 10); }, remove: function () { world.removeImpulseJoint(j, true); } };
      };

      /* ---------- character controller: slopes, steps, snapping, jumping ---------- */
      P.character = function (obj, o) {
        o = o || {}; var r = o.radius || .4, h = o.height || 1.8;
        var b = P.body(obj, { type: "kinematic", shape: "capsule", radius: r, height: h, offset: [0, h / 2, 0] });
        var cc = world.createCharacterController(.02); cc.enableAutostep(o.step || .4, .2, true); cc.enableSnapToGround(.3); cc.setMaxSlopeClimbAngle((o.slope || 45) * D2R); cc.setApplyImpulsesToDynamicBodies(true);
        var c = { body: b, controller: cc, vy: 0, grounded: false, speed: o.speed || 6, jumpV: o.jump || 9,
          update: function (dt, input, wantJump) {
            input = input || W.input || { x: 0, z: 0 }; var g = world.gravity.y;
            c.vy = c.grounded && c.vy < 0 ? -1 : c.vy + g * dt;
            if (wantJump && c.grounded) { c.vy = c.jumpV; if (W.squash) W.squash(obj, .4); if (F && F.sfx) F.sfx("jump", { vol: .5 }); }
            var d = { x: (input.x || 0) * c.speed * dt, y: c.vy * dt, z: (input.z || 0) * c.speed * dt };
            cc.computeColliderMovement(b.collider, d); var m = cc.computedMovement(), was = c.grounded; c.grounded = cc.computedGrounded();
            var t = b.rb.translation(); b.rb.setNextKinematicTranslation({ x: t.x + m.x, y: t.y + m.y, z: t.z + m.z });
            if (c.grounded && !was && c.vy < -6 && W.land) W.land(obj, Math.min(1.2, -c.vy / 20));
            if (Math.abs(d.x) + Math.abs(d.z) > 1e-4) obj.rotation.y = Math.atan2(d.x, d.z);
            return c;
          } };
        chars.push(c); return c;
      };

      /* ---------- raycast vehicle: suspension, steering, engine, brakes ---------- */
      P.vehicle = function (chassis, o) {
        o = o || {}; var b = P.body(chassis, { mass: o.mass || 8, shape: "box", size: o.size, angularDamping: 1.5 }), vc = world.createVehicleController(b.rb);
        var hs = b.size, wy = -hs[1] / 2, wheels = o.wheels || [[-hs[0] / 2, wy, hs[2] * .35], [hs[0] / 2, wy, hs[2] * .35], [-hs[0] / 2, wy, -hs[2] * .35], [hs[0] / 2, wy, -hs[2] * .35]];
        var rad = o.radius || .4, rest = o.suspension || .35;
        wheels.forEach(function (w) { vc.addWheel(v3(w), { x: 0, y: -1, z: 0 }, { x: -1, y: 0, z: 0 }, rest, rad); });
        wheels.forEach(function (w, i) { vc.setWheelSuspensionStiffness && vc.setWheelSuspensionStiffness(i, o.stiffness || 24); vc.setWheelFrictionSlip && vc.setWheelFrictionSlip(i, o.grip || 2.2); });
        var v = { body: b, controller: vc, wheelMeshes: o.wheelMeshes || [], steerMax: (o.steer || 30) * D2R, power: o.power || 40,
          drive: function (throttle, steer, brake) {
            for (var i = 0; i < wheels.length; i++) { var front = wheels[i][2] > 0; if (front) vc.setWheelSteering(i, -(steer || 0) * v.steerMax); vc.setWheelEngineForce(i, front ? 0 : (throttle || 0) * v.power); vc.setWheelBrake(i, (brake || 0) * 1.5); }
            return v; },
          speed: function () { return vc.currentVehicleSpeed ? vc.currentVehicleSpeed() : b.speed(); } };
        vehicles.push({ v: v, wheels: wheels, rad: rad }); return v;
      };

      /* ---------- ragdoll: jointed body parts that tumble on hits ---------- */
      P.ragdoll = function (pos, o) {
        o = o || {}; var s = o.scale || 1, p = v3(pos), c = o.color || "#f0b98a", shirt = o.shirt || "#4a7bd0";
        var part = function (sz, y, x, col) { return P.spawn("box", [p.x + x * s, p.y + y * s, p.z], { size: [sz[0] * s, sz[1] * s, sz[2] * s], color: col, mass: .6 * s, angularDamping: .6 }); };
        var torso = part([.5, .7, .3], 1.25, 0, shirt), head = P.spawn("ball", [p.x, p.y + 1.85 * s, p.z], { radius: .2 * s, color: c, bounce: .1, mass: .3 });
        var la = part([.15, .55, .15], 1.3, -.4, c), ra = part([.15, .55, .15], 1.3, .4, c), ll = part([.18, .7, .18], .45, -.14, "#33405a"), rl = part([.18, .7, .18], .45, .14, "#33405a");
        var J = function (a, c2, A, B) { P.joint(a, c2, { type: "ball", anchorA: A.map(function (x) { return x * s; }), anchorB: B.map(function (x) { return x * s; }) }); };
        J(torso, head, [0, .37, 0], [0, -.22, 0]); J(torso, la, [-.3, .3, 0], [0, .28, 0]); J(torso, ra, [.3, .3, 0], [0, .28, 0]); J(torso, ll, [-.14, -.37, 0], [0, .36, 0]); J(torso, rl, [.14, -.37, 0], [0, .36, 0]);
        var parts = [torso, head, la, ra, ll, rl];
        return { parts: parts, head: head, torso: torso, impulse: function (v) { parts.forEach(function (b) { b.impulse(v3(v)); }); }, remove: function () { parts.forEach(function (b) { b.remove(); }); } };
      };

      /* ---------- forces, destruction, fields ---------- */
      P.explode = function (pos, o) {
        o = o || {}; var c = v3(pos), rad = o.radius || 6, force = o.force || 30, up = o.up == null ? .5 : o.up;
        bodies.forEach(function (b) { if (b.type !== "dynamic") return; var t = b.rb.translation(), dx = t.x - c.x, dy = t.y - c.y, dz = t.z - c.z, d = Math.hypot(dx, dy, dz);
          if (d > rad || d < 1e-4) return; var k = force * (1 - d / rad) * b.rb.mass(); b.rb.applyImpulse({ x: dx / d * k, y: (dy / d + up) * k, z: dz / d * k }, true); b.rb.applyTorqueImpulse({ x: (Math.random() - .5) * k * .2, y: (Math.random() - .5) * k * .2, z: (Math.random() - .5) * k * .2 }, true); });
        if (o.fx !== false && W.impact) { W.impact(new T.Vector3(c.x, c.y, c.z), Math.min(1.2, force / 30), { vfx: "poof" }); W.vfx && W.vfx(new T.Vector3(c.x, c.y, c.z), "sparks", { count: 16 }); }
        return P;
      };
      P.shatter = function (obj, o) {
        o = o || {}; var n = Math.max(2, Math.min(o.pieces || 8, 27)), box = new T.Box3().setFromObject(obj), s = new T.Vector3(), ctr = new T.Vector3(); box.getSize(s); box.getCenter(ctr);
        var per = Math.max(1, Math.round(Math.cbrt(n))), cs = [s.x / per, s.y / per, s.z / per], color = "#c8a27a", out = [];
        obj.traverse(function (m) { if (m.isMesh && m.material && m.material.color && color === "#c8a27a") color = "#" + m.material.color.getHexString(); });
        var bb = bodies.forEach(function (b) { if (b.node === obj) b.remove(true); });
        if (obj.parent) obj.parent.remove(obj);
        for (var x = 0; x < per; x++) for (var y = 0; y < per; y++) for (var z = 0; z < per; z++) {
          var pc = P.spawn("box", [box.min.x + cs[0] * (x + .5), box.min.y + cs[1] * (y + .5), box.min.z + cs[2] * (z + .5)], { size: [cs[0] * .92, cs[1] * .92, cs[2] * .92], color: o.color || color, mass: .2 });
          var dir = pc.node.position.clone().sub(ctr).normalize().multiplyScalar(o.force || 3); dir.y += 2; pc.impulse([dir.x * .2, dir.y * .2, dir.z * .2]); out.push(pc);
          if (o.life !== 0) (function (b) { setTimeout(function () { b.remove(); }, (o.life || 6) * 1000 + Math.random() * 1000); })(pc);
        }
        if (W.impact) W.impact(ctr, .5, { vfx: "poof" }); return out;
      };
      P.breakable = function (b, o) { o = o || {}; var prev = b.o.onHit; b.o.onHit = function (other, info) { if (prev) prev(other, info); if (b.alive && info && info.speed > (o.threshold || 6)) { setTimeout(function () { if (b.alive) { var pcs = P.shatter(b.node, o); if (o.onBreak) o.onBreak(pcs); } }, 0); } }; return b; };
      P.water = function (o) { o = o || {}; fields.push({ kind: "water", y: o.y || 0, density: o.density || 1.6, drag: o.drag || 2.5 }); return P; };
      P.wind = function (dir, o) { fields.push({ kind: "wind", v: v3(dir), gust: (o && o.gust) || .3 }); return P; };
      P.attractor = function (pos, o) { o = o || {}; var f = { kind: "attract", p: v3(pos), k: o.strength || 30, r: o.radius || 8 }; fields.push(f); return { move: function (p) { f.p = v3(p); }, remove: function () { fields.splice(fields.indexOf(f), 1); } }; };
      function applyFields(dt) {
        if (!fields.length) return;
        bodies.forEach(function (b) { if (b.type !== "dynamic") return; var t = b.rb.translation(), m = b.rb.mass();
          fields.forEach(function (f) {
            if (f.kind === "water") { var depth = f.y - (t.y - b.size[1] / 2); if (depth > 0) { var sub = Math.min(1, depth / b.size[1]), l = b.rb.linvel(); b.rb.addForce({ x: -l.x * f.drag * m * sub, y: (-world.gravity.y * f.density * sub - l.y * f.drag) * m, z: -l.z * f.drag * m * sub }, true); } }
            else if (f.kind === "wind") { var g = 1 + Math.sin((W.time || 0) * 1.7 + t.x) * f.gust; b.rb.addForce({ x: f.v.x * g * m, y: f.v.y * g * m, z: f.v.z * g * m }, true); }
            else if (f.kind === "attract") { var dx = f.p.x - t.x, dy = f.p.y - t.y, dz = f.p.z - t.z, d = Math.hypot(dx, dy, dz); if (d < f.r && d > .2) { var k = f.k * m * (1 - d / f.r) / d; b.rb.addForce({ x: dx * k, y: dy * k, z: dz * k }, true); } }
          }); });
      }

      /* ---------- queries and world controls ---------- */
      P.ground = function (o) { o = o || {}; var s = o.size || W.size || 60, g = new T.Object3D(); g.position.set(0, -.5, 0); return P.body(g, { type: "fixed", size: [s, 1, s], friction: o.friction }); };
      P.ray = function (from, dir, max) {
        var f = v3(from), d = v3(dir), l = Math.hypot(d.x, d.y, d.z) || 1; d.x /= l; d.y /= l; d.z /= l;
        var h = world.castRay(new R.Ray(f, d), max || 100, true); if (!h) return null;
        return { body: bodies.get(h.collider.handle) || null, distance: h.timeOfImpact, point: [f.x + d.x * h.timeOfImpact, f.y + d.y * h.timeOfImpact, f.z + d.z * h.timeOfImpact] };
      };
      P.overlap = function (pos, radius) { var out = []; world.intersectionsWithShape(v3(pos), { x: 0, y: 0, z: 0, w: 1 }, new R.Ball(radius || 1), function (c) { var b = bodies.get(c.handle); if (b) out.push(b); return true; }); return out; };
      P.gravity = function (g) { if (!g) { var w = world.gravity; return [w.x, w.y, w.z]; } world.gravity = v3(g); return P; };
      P.pause = function (on) { paused = on !== false; return P; };
      P.slowmo = function (k) { timeScale = Math.max(.05, Math.min(2, k == null ? .3 : k)); return P; };

      // fixed 60 Hz steps for stable stacking, then sync meshes
      W.updaters.push(function (dt) {
        if (paused) return;
        acc = Math.min(acc + dt * timeScale, STEP * 5);
        while (acc >= STEP) {
          applyFields(STEP);
          vehicles.forEach(function (e) { e.v.controller.updateVehicle(STEP); });
          world.step(events); acc -= STEP;
          events.drainCollisionEvents(function (h1, h2, started) {
            var a = bodies.get(h1), c = bodies.get(h2); if (!a && !c) return;
            if (!started) { if (a && a.o.onExit) a.o.onExit(c || null); if (c && c.o.onExit) c.o.onExit(a || null); return; }
            var va = a ? a.rb.linvel() : { x: 0, y: 0, z: 0 }, vb = c ? c.rb.linvel() : { x: 0, y: 0, z: 0 }, info = { speed: Math.hypot(va.x - vb.x, va.y - vb.y, va.z - vb.z) };
            [[a, c], [c, a]].forEach(function (pr) { var me = pr[0]; if (!me) return;
              if (me.o.onEnter && me.o.sensor) me.o.onEnter(pr[1] || null);
              if (me.o.onHit) me.o.onHit(pr[1] || null, info);
              if (me.o.impactSfx !== false && F && F.sfx && info.speed > 3 && me.type === "dynamic" && (!me._lastSfx || W.time - me._lastSfx > .15)) { me._lastSfx = W.time; F.sfx(me.o.impactSfx || "hit", { vol: Math.min(.6, info.speed / 25), pitch: .8 + Math.random() * .4 }); } });
          });
        }
        bodies.forEach(function (b) { if (b.type === "fixed") return; var t = b.rb.translation(), r = b.rb.rotation(); b.node.position.set(t.x, t.y, t.z); if (!b.o.lockRotation) b.node.quaternion.set(r.x, r.y, r.z, r.w); });
        vehicles.forEach(function (e) { e.v.wheelMeshes.forEach(function (m, i) { if (!m) return; var cp = e.wheels[i], sl = e.v.controller.wheelSuspensionLength(i) || 0; m.position.set(cp[0], cp[1] - sl, cp[2]); m.rotation.set(e.v.controller.wheelRotation(i) || 0, e.v.controller.wheelSteering(i) || 0, 0, "YXZ"); }); });
      });
      W.physics = P; return P;
    });
  }
  S.physics = physics;
})(typeof window !== "undefined" ? window : this);
