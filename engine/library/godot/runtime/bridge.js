// Sailor web bridge for Godot games (engine-owned). Godot polls window.__sailorQ each frame:
// "ev:<event>" fires a rule event, "own:<item>:<n>" sets owned_<item>, "pause"/"resume" freeze the game,
// "shop:ready" shows the HUD Shop button. Shop and ads stay the Sailor runtimes injected by the server.
(function () {
  if (window.SailorGodot) return;
  var Q = window.__sailorQ = window.__sailorQ || [];
  function push(e) { Q.push(e); }
  function buzz(ms) { try { navigator.vibrate && navigator.vibrate(ms || 12); } catch (e) {} }
  var seen = {}, shopOn = false, adsOn = false;
  function sync(own) {
    own = own || {};
    Object.keys(own).forEach(function (id) {
      var n = own[id] | 0;
      push("own:" + id + ":" + n);
      if (n > (seen[id] | 0)) { seen[id] = n; push("ev:shop." + id + ".owned"); }
    });
  }
  function hookShop() {
    var S = window.SailorShop; if (!S || shopOn) return; shopOn = true;
    if (S.onChange) S.onChange(sync);
    if (S.restore) Promise.resolve(S.restore()).then(sync, function () {});
    if (S.items && S.items.length) push("shop:ready");
  }
  function hookAds() {
    var A = window.SailorAds; if (!A || adsOn) return; adsOn = true;
    ["reward", "interstitial"].forEach(function (m) {
      var f = A[m]; if (typeof f !== "function") return;
      A[m] = function (o) { push("pause"); var p = Promise.resolve().then(function () { return f.call(A, o); });
        p.then(function () { push("resume"); }, function () { push("resume"); }); return p; };
    });
  }
  hookShop(); hookAds();
  var tries = 0, t = setInterval(function () { hookShop(); hookAds(); if ((shopOn && adsOn) || ++tries > 40) clearInterval(t); }, 250);
  document.addEventListener("visibilitychange", function () { push(document.hidden ? "pause" : "resume"); });

  function price(it) { var p = it.priceUsd != null ? it.priceUsd : it.price; return "$" + Number(p || 0).toFixed(2); }
  function sheet() {
    var S = window.SailorShop, items = (S && S.items) || [];
    if (!items.length) { push("ev:shop.unavailable"); return; }
    var old = document.getElementById("sl-godot-shop"); if (old) old.remove();
    push("pause");
    var box = document.createElement("div"); box.id = "sl-godot-shop";
    box.style.cssText = "position:fixed;left:0;right:0;bottom:0;z-index:2147483000;background:rgba(15,32,44,.97);color:#fff;border-radius:22px 22px 0 0;padding:18px 16px calc(22px + env(safe-area-inset-bottom));font:600 15px system-ui,sans-serif;display:grid;gap:10px;max-height:70vh;overflow:auto;touch-action:pan-y";
    var head = document.createElement("div"); head.style.cssText = "display:flex;justify-content:space-between;align-items:center";
    var h = document.createElement("b"); h.textContent = "Shop"; h.style.fontSize = "18px";
    var x = document.createElement("button"); x.textContent = "×"; x.setAttribute("aria-label", "Close shop");
    x.style.cssText = "background:none;border:0;color:#fff;font-size:26px;min-width:44px;min-height:44px";
    head.appendChild(h); head.appendChild(x); box.appendChild(head);
    function close() { box.remove(); push("resume"); push("ev:shop.close"); }
    x.onclick = close;
    items.forEach(function (it) {
      var b = document.createElement("button"), owned = S.has && S.has(it.id) && it.kind !== "repeat";
      b.style.cssText = "display:flex;justify-content:space-between;gap:12px;padding:14px 16px;min-height:52px;border-radius:14px;border:0;background:" + (owned ? "#3b5566" : "#ffd24a") + ";color:" + (owned ? "#cfe" : "#3a2600") + ";font:700 15px system-ui,sans-serif";
      var nm = document.createElement("span"); nm.textContent = it.name;
      var pr = document.createElement("span"); pr.textContent = owned ? "Owned" : price(it);
      b.appendChild(nm); b.appendChild(pr);
      b.onclick = function () { if (owned) return; buzz(); G.buy(it.id).then(close, function () {}); };
      box.appendChild(b);
    });
    document.body.appendChild(box);
  }
  var G = window.SailorGodot = {
    buy: function (id) {
      var S = window.SailorShop;
      if (!S || !S.buy) { push("ev:shop.unavailable"); return Promise.reject(new Error("No shop")); }
      return Promise.resolve().then(function () { return S.buy(id); }).then(function (own) { if (own && typeof own === "object") sync(own); buzz(30); return own; },
        function (e) { push("ev:shop." + id + ".cancel"); throw e; });
    },
    openShop: sheet,
    reward: function (ev, fail) {
      var A = window.SailorAds, no = "ev:" + (fail || "ad.unavailable");
      if (!A || !A.reward) { push(no); return; }
      A.reward({ placement: ev }).then(function (ok) { push(ok === false ? no : "ev:" + ev); }, function () { push(no); });
    },
    interstitial: function (ev) {
      var A = window.SailorAds, done = function () { if (ev) push("ev:" + ev); };
      if (!A || !A.interstitial) { done(); return; }
      A.interstitial({ placement: ev || "between" }).then(done, done);
    },
    buzz: buzz,
    push: push,
  };
})();
