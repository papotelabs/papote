// What a view's worker can no longer reach: the prelude of every view (src/plugins/workerPrelude.ts
// says why). A module of its own, served by the app (`script-src 'self'`): each view's Blob module
// imports it on its first line, so it runs before the view's body, in a scope the view cannot
// shadow. It throws when one of these globals survives, and the view fails to start.
"use strict";
(function () {
  var REMOVED_GLOBALS = [
    "fetch", "XMLHttpRequest", "WebSocket", "WebSocketStream", "EventSource", "WebTransport", "RTCPeerConnection",
    "webkitRTCPeerConnection", "TCPSocket", "UDPSocket", "TCPServerSocket", "caches", "Worker", "SharedWorker",
    "indexedDB", "BroadcastChannel", "importScripts", "webkitRequestFileSystem", "webkitRequestFileSystemSync",
    "webkitResolveLocalFileSystemURL", "webkitResolveLocalFileSystemSyncURL", "cookieStore",
  ];
  var REMOVED_NAVIGATOR = ["storage", "storageBuckets", "locks", "serviceWorker", "usb", "hid", "serial"];
  // Any other global named for a connection (a socket or transport API a later WebView2 ships).
  var REMOVED_PATTERN = /socket|transport/i;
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

  // The names of `target` and its prototypes that match REMOVED_PATTERN.
  function matching(target) {
    var out = [];
    for (var o = target; o !== null; o = Object.getPrototypeOf(o)) {
      var names = Object.getOwnPropertyNames(o);
      for (var k = 0; k < names.length; k++) {
        if (REMOVED_PATTERN.test(names[k]) && out.indexOf(names[k]) < 0) out.push(names[k]);
      }
    }
    return out;
  }

  var left = [];
  var names = REMOVED_GLOBALS.concat(matching(globalThis).filter(function (n) { return REMOVED_GLOBALS.indexOf(n) < 0; }));
  for (var i = 0; i < names.length; i++) {
    if (!strip(globalThis, names[i])) left.push(names[i]);
  }
  for (var j = 0; j < REMOVED_NAVIGATOR.length; j++) {
    if (!strip(globalThis.navigator, REMOVED_NAVIGATOR[j])) left.push("navigator." + REMOVED_NAVIGATOR[j]);
  }
  if (left.length > 0) throw new Error("Papote could not close this view's way out: " + left.join(", "));
})();
