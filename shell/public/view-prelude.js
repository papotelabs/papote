// What a view's worker can no longer reach: the prelude of every view (src/plugins/workerPrelude.ts
// says why). A module of its own, served by the app (`script-src 'self'`): each view's Blob module
// imports it on its first line, so it runs before the view's body, in a scope the view cannot
// shadow. It throws when one of these globals survives, and the view fails to start.
"use strict";
(function () {
  var REMOVED_GLOBALS = [
    "fetch", "XMLHttpRequest", "WebSocket", "EventSource", "WebTransport", "RTCPeerConnection",
    "webkitRTCPeerConnection", "caches", "Worker", "SharedWorker", "indexedDB", "BroadcastChannel",
    "importScripts",
  ];
  var REMOVED_NAVIGATOR = ["storage", "locks", "serviceWorker"];
  var has = Object.prototype.hasOwnProperty;

  // Removes `name` from `target` and every prototype it inherits from; true when it is gone.
  function strip(target, name) {
    if (target == null) return true;
    for (var o = target; o !== null; o = Object.getPrototypeOf(o)) {
      if (!has.call(o, name)) continue;
      Reflect.deleteProperty(o, name); // false when non-configurable: overwritten below
      if (has.call(o, name)) {
        try { Object.defineProperty(o, name, { value: undefined, writable: false, configurable: false }); } catch { /* checked below */ }
      }
    }
    return target[name] === undefined;
  }

  var left = [];
  for (var i = 0; i < REMOVED_GLOBALS.length; i++) {
    if (!strip(globalThis, REMOVED_GLOBALS[i])) left.push(REMOVED_GLOBALS[i]);
  }
  for (var j = 0; j < REMOVED_NAVIGATOR.length; j++) {
    if (!strip(globalThis.navigator, REMOVED_NAVIGATOR[j])) left.push("navigator." + REMOVED_NAVIGATOR[j]);
  }
  if (left.length > 0) throw new Error("Papote could not close this view's way out: " + left.join(", "));
})();
