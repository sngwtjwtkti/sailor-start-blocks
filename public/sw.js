/* Sailor push service worker: shows creator broadcasts for games a player opted into. */
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("push", (e) => {
  let d = {};
  try { d = e.data ? e.data.json() : {}; } catch (_) { d = { body: e.data && e.data.text() }; }
  // On Android the boat is the small icon (badge); no large picture, like native apps. Desktop keeps the round icon.
  const android = /android/i.test((self.navigator && self.navigator.userAgent) || "");
  e.waitUntil(
    self.registration.showNotification(d.title || "Sailor", {
      body: d.body || "",
      icon: android ? "/notif-blank.png" : "/notif-icon-192.png",
      badge: "/notif-badge-96.png",
      tag: d.tag || d.game || "sailor",
      data: { url: d.url || "/" },
      vibrate: [60, 40, 60],
      renotify: !!d.tag,
    }).then(() => {
      // App icon badge (Android and installed iPhone apps); cleared when Sailor is opened.
      try { if (self.navigator && self.navigator.setAppBadge) return self.navigator.setAppBadge(); } catch (_) {}
    }),
  );
});
self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  const url = (e.notification.data && e.notification.data.url) || "/";
  e.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((list) => {
      for (const c of list) {
        if ("focus" in c) return c.focus().then((w) => (w && "navigate" in w ? w.navigate(url).catch(() => w) : w));
      }
      return self.clients.openWindow(url);
    }),
  );
});
