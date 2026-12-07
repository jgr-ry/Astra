// The island on the phone's service worker (crates/astra-app/src/push.rs):
// shows the PC's alerts that arrive by Web Push as the iPhone's own
// notifications, and opens the page when one is tapped. Nothing else: no
// cache, no requests of its own. Safari revokes the permission of a site that
// receives a push and shows nothing (Apple, "Sending web push notifications
// in web apps and browsers"), so every push shows one.
"use strict";

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));

self.addEventListener("push", (e) => {
  let d = {};
  try {
    d = e.data ? e.data.json() : {};
  } catch (_) {
    d = {};
  }
  const title = typeof d.t === "string" && d.t ? d.t : "ASTRA";
  const options = {
    body: typeof d.b === "string" ? d.b : "",
    // The same tag replaces the one before (the timer, an agent asking).
    tag: typeof d.tag === "string" ? d.tag : "astra",
    data: { kind: typeof d.k === "string" ? d.k : "" },
    icon: "/r/icon.svg",
    // Not silent: the iPhone's notification sound, unless it is silenced.
    silent: false,
  };
  e.waitUntil(self.registration.showNotification(title, options));
});

self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  e.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((list) => {
      for (const c of list) {
        if ("focus" in c) return c.focus();
      }
      // The page keeps its secret on the phone (localStorage): the address alone opens it.
      return self.clients.openWindow("/r");
    }),
  );
});
