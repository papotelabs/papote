/* Triangle morph: a set of N free triangles that go from a base shape to a target shape.
 *
 * Each triangle's three points move on their own (own delay, own curve, own easing), so a
 * triangle stretches, flips and folds on its way; its fill and its outline change colour as it goes.
 * The engine knows nothing of the DOM: createMorph(config).frameAt(seconds) gives the triangles of
 * one frame in pixels. drawFrame() paints one on a canvas, play() animates a canvas, and cli.js
 * renders the same frames into a GIF.
 *
 * Plain script, no dependencies: works as <script src="morph.js"> (window.TriMorph) and require().
 */
(function (root, factory) {
  var api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.TriMorph = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  // ---------------------------------------------------------------- random

  function rng(seed) {
    var a = (seed >>> 0) || 0x9e3779b9;
    return function () {
      a = (a + 0x6d2b79f5) | 0;
      var t = Math.imul(a ^ (a >>> 15), 1 | a);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  // ---------------------------------------------------------------- colours

  // Papote's logo palette (the mockup's variables), usable by name anywhere a colour is expected.
  var NAMED = {
    tangerine: '#FF7043', acc: '#FF7043', tangerine2: '#FFA27F', acc2: '#FFA27F',
    plum: '#2A2238', ink: '#2A2238', plum2: '#5E4E75', ink2: '#5E4E75',
    lilac: '#B7ABC6', lobe: '#B7ABC6', cream: '#FFF8F1', bg: '#FFF8F1', night: '#1E1A26',
    line: '#EADFD3', muted: '#7A6F85', white: '#FFFFFF', black: '#000000',
  };

  function parseColor(c) {
    if (c == null || c === '' || c === 'none' || c === 'transparent') return [0, 0, 0, 0];
    if (Array.isArray(c)) return [+c[0], +c[1], +c[2], c.length > 3 ? +c[3] : 1];
    var s = String(c).trim();
    var m = /^var\(--([\w-]+)\)$/.exec(s);
    if (m) s = m[1];
    if (NAMED[s.toLowerCase()]) s = NAMED[s.toLowerCase()];
    if (s[0] === '#') {
      var h = s.slice(1);
      if (h.length === 3 || h.length === 4) h = h.split('').map(function (x) { return x + x; }).join('');
      if (!/^[0-9a-f]{6}([0-9a-f]{2})?$/i.test(h)) throw new Error('Bad colour: ' + c);
      var n = parseInt(h.slice(0, 6), 16);
      return [(n >> 16) & 255, (n >> 8) & 255, n & 255, h.length === 8 ? parseInt(h.slice(6), 16) / 255 : 1];
    }
    m = /^rgba?\(([^)]+)\)$/i.exec(s);
    if (m) {
      var p = m[1].split(/[\s,/]+/).filter(Boolean).map(parseFloat);
      return [p[0], p[1], p[2], p.length > 3 ? p[3] : 1];
    }
    throw new Error('Unknown colour: ' + c + ' (use #hex, rgb(), or one of ' + Object.keys(NAMED).join(', ') + ')');
  }

  function colorList(v) {
    if (v == null || v === '') return null;
    if (typeof v === 'string') v = v.split(/\s*[,;]\s*|\s+(?=#)/).filter(Boolean);
    if (!Array.isArray(v) || (v.length && typeof v[0] === 'number')) v = [v];
    return v.map(parseColor);
  }

  function toCss(c) {
    return 'rgba(' + Math.round(c[0]) + ',' + Math.round(c[1]) + ',' + Math.round(c[2]) + ',' + (+c[3]).toFixed(3) + ')';
  }

  function srgbToLin(c) { c /= 255; return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); }
  function linToSrgb(c) {
    c = c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(Math.max(c, 0), 1 / 2.4) - 0.055;
    return Math.max(0, Math.min(255, c * 255));
  }
  function toOklab(c) {
    var r = srgbToLin(c[0]), g = srgbToLin(c[1]), b = srgbToLin(c[2]);
    var l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    var m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    var s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [
      0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
      1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
      0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ];
  }
  function fromOklab(L, A, B) {
    var l = L + 0.3963377774 * A + 0.2158037573 * B;
    var m = L - 0.1055613458 * A - 0.0638541728 * B;
    var s = L - 0.0894841775 * A - 1.291485548 * B;
    l = l * l * l; m = m * m * m; s = s * s * s;
    return [
      linToSrgb(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
      linToSrgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
      linToSrgb(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
    ];
  }

  // Mix two colours; `spin` turns the hue by that many degrees (in OKLab), for a rainbow mid-way.
  function mix(c0, c1, t, space, spin) {
    // A transparent end takes the other end's hue, so a fade does not go through black.
    if (c0[3] === 0 && c1[3] > 0) c0 = [c1[0], c1[1], c1[2], 0];
    if (c1[3] === 0 && c0[3] > 0) c1 = [c0[0], c0[1], c0[2], 0];
    var a = c0[3] + (c1[3] - c0[3]) * t;
    if (space === 'rgb' && !spin) {
      return [c0[0] + (c1[0] - c0[0]) * t, c0[1] + (c1[1] - c0[1]) * t, c0[2] + (c1[2] - c0[2]) * t, a];
    }
    var p, q;
    if (space === 'oklch') {
      // Lightness, chroma and hue apart, the hue the short way round: no grey or muddy middle.
      var o0 = toOklab(c0), o1 = toOklab(c1);
      var C0 = Math.hypot(o0[1], o0[2]), C1 = Math.hypot(o1[1], o1[2]);
      var h0 = Math.atan2(o0[2], o0[1]), h1 = Math.atan2(o1[2], o1[1]);
      if (C0 < 0.02) h0 = h1;
      if (C1 < 0.02) h1 = h0;
      var dh = h1 - h0;
      if (dh > Math.PI) dh -= 2 * Math.PI;
      if (dh < -Math.PI) dh += 2 * Math.PI;
      var Lm = o0[0] + (o1[0] - o0[0]) * t, Cm = C0 + (C1 - C0) * t, hm = h0 + dh * t + (spin ? (spin * Math.PI) / 180 : 0);
      var rgbm = fromOklab(Lm, Cm * Math.cos(hm), Cm * Math.sin(hm));
      return [rgbm[0], rgbm[1], rgbm[2], a];
    }
    if (space === 'rgb') {
      var mixed = [c0[0] + (c1[0] - c0[0]) * t, c0[1] + (c1[1] - c0[1]) * t, c0[2] + (c1[2] - c0[2]) * t];
      p = toOklab(mixed); q = p;
    } else {
      p = toOklab(c0); q = toOklab(c1);
    }
    var L = p[0] + (q[0] - p[0]) * t, A = p[1] + (q[1] - p[1]) * t, B = p[2] + (q[2] - p[2]) * t;
    if (spin) {
      var ang = (spin * Math.PI) / 180, cs = Math.cos(ang), sn = Math.sin(ang);
      var chroma = Math.hypot(A, B);
      if (chroma < 0.04) { A = 0.04; B = 0; chroma = 0.04; } // greys get a little colour to turn
      var A2 = A * cs - B * sn; B = A * sn + B * cs; A = A2;
    }
    var rgb = fromOklab(L, A, B);
    return [rgb[0], rgb[1], rgb[2], a];
  }

  // ---------------------------------------------------------------- easing

  var EASINGS = {
    linear: function (t) { return t; },
    inOutSine: function (t) { return 0.5 - 0.5 * Math.cos(Math.PI * t); },
    inOutCubic: function (t) { return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2; },
    inOutQuint: function (t) { return t < 0.5 ? 16 * t * t * t * t * t : 1 - Math.pow(-2 * t + 2, 5) / 2; },
    outCubic: function (t) { return 1 - Math.pow(1 - t, 3); },
    inOutBack: function (t) {
      var c = 1.70158 * 1.525;
      return t < 0.5 ? (Math.pow(2 * t, 2) * ((c + 1) * 2 * t - c)) / 2 : (Math.pow(2 * t - 2, 2) * ((c + 1) * (t * 2 - 2) + c) + 2) / 2;
    },
    outBack: function (t) { var c = 1.70158; return 1 + (c + 1) * Math.pow(t - 1, 3) + c * Math.pow(t - 1, 2); },
    outElastic: function (t) {
      if (t === 0 || t === 1) return t;
      return Math.pow(2, -10 * t) * Math.sin((t * 10 - 0.75) * ((2 * Math.PI) / 3)) + 1;
    },
    outBounce: function (t) {
      var n = 7.5625, d = 2.75;
      if (t < 1 / d) return n * t * t;
      if (t < 2 / d) return n * (t -= 1.5 / d) * t + 0.75;
      if (t < 2.5 / d) return n * (t -= 2.25 / d) * t + 0.9375;
      return n * (t -= 2.625 / d) * t + 0.984375;
    },
  };
  var MIXED = ['inOutSine', 'inOutCubic', 'inOutQuint', 'outBack', 'inOutBack', 'outCubic'];

  // ---------------------------------------------------------------- geometry

  function cross(a, b, c) { return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]); }
  function polyArea2(p) {
    var s = 0;
    for (var i = 0; i < p.length; i++) { var a = p[i], b = p[(i + 1) % p.length]; s += a[0] * b[1] - b[0] * a[1]; }
    return s;
  }
  function triArea(t) { return Math.abs(cross(t[0], t[1], t[2])) / 2; }
  function d2(a, b) { var x = a[0] - b[0], y = a[1] - b[1]; return x * x + y * y; }
  function centroid(t) { return [(t[0][0] + t[1][0] + t[2][0]) / 3, (t[0][1] + t[1][1] + t[2][1]) / 3]; }

  function cleanPoly(pts) {
    var out = [];
    for (var i = 0; i < pts.length; i++) {
      var p = pts[i];
      if (!out.length || d2(out[out.length - 1], p) > 1e-12) out.push([+p[0], +p[1]]);
    }
    if (out.length > 1 && d2(out[0], out[out.length - 1]) <= 1e-12) out.pop();
    var changed = true;
    while (changed && out.length > 3) {
      changed = false;
      for (var j = 0; j < out.length; j++) {
        var a = out[(j - 1 + out.length) % out.length], b = out[j], c = out[(j + 1) % out.length];
        if (Math.abs(cross(a, b, c)) < 1e-10) { out.splice(j, 1); changed = true; break; }
      }
    }
    return out;
  }

  // Ear clipping: a simple polygon (no holes) into triangles, all counter-clockwise.
  function earClip(pts) {
    var p = cleanPoly(pts);
    if (p.length < 3) return [];
    if (polyArea2(p) < 0) p.reverse();
    var idx = p.map(function (_, i) { return i; });
    var tris = [];
    while (idx.length > 3) {
      var L = idx.length, found = -1;
      for (var i = 0; i < L && found < 0; i++) {
        var a = p[idx[(i - 1 + L) % L]], b = p[idx[i]], c = p[idx[(i + 1) % L]];
        if (cross(a, b, c) <= 1e-12) continue;
        var ok = true;
        for (var j = 0; j < L && ok; j++) {
          var q = p[idx[j]];
          if (q === a || q === b || q === c) continue;
          if (cross(a, b, q) > 1e-12 && cross(b, c, q) > 1e-12 && cross(c, a, q) > 1e-12) ok = false;
        }
        if (ok) found = i;
      }
      if (found < 0) found = 0; // self-intersecting input: clip anyway rather than loop
      var f = found;
      tris.push([p[idx[(f - 1 + L) % L]], p[idx[f]], p[idx[(f + 1) % L]]]);
      idx.splice(f, 1);
    }
    tris.push([p[idx[0]], p[idx[1]], p[idx[2]]]);
    return tris;
  }

  // Ear clipping makes fans of slivers; flipping shared edges until each is Delaunay evens them out.
  function angleAt(o, a, b) {
    var ux = a[0] - o[0], uy = a[1] - o[1], vx = b[0] - o[0], vy = b[1] - o[1];
    var den = Math.hypot(ux, uy) * Math.hypot(vx, vy);
    return den ? Math.acos(Math.max(-1, Math.min(1, (ux * vx + uy * vy) / den))) : 0;
  }
  function key(p) { return p[0].toFixed(9) + ',' + p[1].toFixed(9); }
  // Works on { p: [3 points], piece } objects; only triangles of the same piece are flipped together.
  function delaunayFlip(tris) {
    for (var iter = 0; iter < 4000; iter++) {
      var edges = new Map(), flipped = false;
      for (var t = 0; t < tris.length && !flipped; t++) {
        for (var e = 0; e < 3 && !flipped; e++) {
          var a = tris[t].p[e], b = tris[t].p[(e + 1) % 3];
          var ka = key(a), kb = key(b), k = tris[t].piece + '#' + (ka < kb ? ka + '|' + kb : kb + '|' + ka);
          var other = edges.get(k);
          if (other === undefined) { edges.set(k, t); continue; }
          var t1 = tris[other].p, t2 = tris[t].p;
          var o1 = t1.find(function (p) { var kp = key(p); return kp !== ka && kp !== kb; });
          var o2 = t2.find(function (p) { var kp = key(p); return kp !== ka && kp !== kb; });
          if (!o1 || !o2) continue;
          if (cross(o1, o2, a) * cross(o1, o2, b) >= 0) continue; // quad not convex
          if (angleAt(o1, a, b) + angleAt(o2, a, b) <= Math.PI + 1e-9) continue;
          var n1 = [o1, a, o2], n2 = [o2, b, o1];
          if (cross(n1[0], n1[1], n1[2]) < 0) n1.reverse();
          if (cross(n2[0], n2[1], n2[2]) < 0) n2.reverse();
          tris[other] = Object.assign({}, tris[other], { p: n1 });
          tris[t] = Object.assign({}, tris[t], { p: n2 });
          flipped = true;
        }
      }
      if (!flipped) break;
    }
    return tris;
  }

  // Split the largest triangle on its longest edge until there are n; a piece marked whole is never split
  // (unless nothing else is left to split). The neighbour across that
  // edge (same piece) is split at the same point, so the mesh stays conforming and can be flipped.
  function subdivide(tris, n) {
    while (tris.length < n) {
      var best = 0, bestA = -1, any = tris.some(function (x) { return !x.whole; });
      for (var i = 0; i < tris.length; i++) {
        if (any && tris[i].whole) continue;
        // Longest edge first: splitting slivers' long edges gives inner points the flips can use.
        var q = tris[i].p, A = Math.max(d2(q[0], q[1]), d2(q[1], q[2]), d2(q[2], q[0])) + 4 * triArea(q);
        if (A > bestA) { bestA = A; best = i; }
      }
      var t = tris[best], p = t.p, e = 0, len = -1;
      for (var k = 0; k < 3; k++) { var l = d2(p[k], p[(k + 1) % 3]); if (l > len) { len = l; e = k; } }
      var a = p[e], b = p[(e + 1) % 3], c = p[(e + 2) % 3];
      // Slightly off the middle: midpoints of a fan's edges are all on one circle, which no flip can fix.
      var f = 0.5 + 0.1 * Math.sin(tris.length * 12.9898), m = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
      var ka = key(a), kb = key(b), nb = -1;
      if (tris.length <= n - 2) {
        for (var j = 0; j < tris.length && nb < 0; j++) {
          if (j === best || tris[j].piece !== t.piece) continue;
          var ks = tris[j].p.map(key);
          if (ks.indexOf(ka) >= 0 && ks.indexOf(kb) >= 0) nb = j;
        }
      }
      var parts = [[best, [a, m, c]], [best, [m, b, c]]];
      if (nb >= 0) {
        var o = tris[nb].p.find(function (q) { var kq = key(q); return kq !== ka && kq !== kb; });
        parts.push([nb, ccw([a, m, o])], [nb, ccw([m, b, o])]);
      }
      var add = parts.map(function (pp) { return Object.assign({}, tris[pp[0]], { p: pp[1] }); });
      tris = tris.filter(function (_, idx) { return idx !== best && idx !== nb; }).concat(add);
    }
    return delaunayFlip(tris);
  }

  // ---------------------------------------------------------------- shape sources

  function regular(n, r, rot) {
    var out = [];
    for (var i = 0; i < n; i++) { var a = rot + (2 * Math.PI * i) / n; out.push([r * Math.cos(a), r * Math.sin(a)]); }
    return out;
  }
  function starPts(n, ro, ri) {
    var out = [];
    for (var i = 0; i < n * 2; i++) {
      var a = -Math.PI / 2 + (Math.PI * i) / n, r = i % 2 ? ri : ro;
      out.push([r * Math.cos(a), r * Math.sin(a)]);
    }
    return out;
  }
  // Outline points of round shapes: enough to read as round, few enough to leave room for inner points.
  function segs(n) { return Math.max(10, Math.min(28, Math.round(n / 2.2))); }

  // Each returns { polys: [{ pts, fill? }], fill?, stroke? } in any units; they are fitted afterwards.
  var BUILTINS = {
    square: function () { return { polys: [{ pts: [[-1, -1], [1, -1], [1, 1], [-1, 1]] }], fill: ['plum', 'plum2', '#3B3050'] }; },
    'speech-box': function () {
      return { polys: [{ pts: [[0, 0], [100, 0], [100, 68], [46, 68], [22, 92], [26, 68], [0, 68]] }], fill: ['tangerine', 'tangerine2', '#FF8A5C'] };
    },
    circle: function (n) { return { polys: [{ pts: regular(segs(n), 1, 0) }], fill: ['tangerine', 'tangerine2', '#FF8A5C'] }; },
    triangle: function () { return { polys: [{ pts: regular(3, 1, -Math.PI / 2) }], fill: ['plum2', 'lilac'] }; },
    diamond: function () { return { polys: [{ pts: [[0, -1], [0.75, 0], [0, 1], [-0.75, 0]] }], fill: ['tangerine', 'plum2'] }; },
    hexagon: function () { return { polys: [{ pts: regular(6, 1, -Math.PI / 2) }], fill: ['plum', 'plum2', 'lilac'] }; },
    star: function () { return { polys: [{ pts: starPts(5, 1, 0.45) }], fill: ['#FFB74D', 'tangerine'] }; },
    heart: function (n) {
      var pts = [], k = segs(n) + 8;
      for (var i = 0; i < k; i++) {
        var t = (2 * Math.PI * i) / k;
        pts.push([16 * Math.pow(Math.sin(t), 3), -(13 * Math.cos(t) - 5 * Math.cos(2 * t) - 2 * Math.cos(3 * t) - Math.cos(4 * t))]);
      }
      return { polys: [{ pts: pts }], fill: ['#E8505B', 'tangerine'] };
    },
    // A speech bubble, tail at the bottom left: Papote is a chat.
    bubble: function (n) {
      var pts = [], k = segs(n), a0 = (135 * Math.PI) / 180, a1 = ((105 + 360) * Math.PI) / 180;
      for (var i = 0; i <= k; i++) { var a = a0 + ((a1 - a0) * i) / k; pts.push([Math.cos(a), 0.8 * Math.sin(a)]); }
      pts.push([-0.85, 1.05]);
      return { polys: [{ pts: pts }], fill: ['tangerine', 'tangerine2', '#FF8A5C'] };
    },
    // The tangram bird and square of the 'Papote logo' mockup (ideas.html, sketch 3).
    'tangram-bird': function () {
      return { polys: [
        { pts: '29,53 53,29 29,29', fill: 'acc2' }, { pts: '53,29 77,53 29,53', fill: 'ink2' },
        { pts: '29,53 77,53 53,77', fill: 'acc' }, { pts: '29,53 41,65 17,65 5,53', fill: 'ink' },
        { pts: '71,23 83,35 71,47 59,35', fill: 'ink' }, { pts: '71,23 83,35 95,23', fill: 'acc' },
        { pts: '71,47 83,35 95,47', fill: 'acc' },
      ] };
    },
    'tangram-square': function () {
      return { polys: [
        { pts: '10,10 90,10 50,50', fill: 'ink2' }, { pts: '10,10 50,50 10,90', fill: 'acc' },
        { pts: '90,50 90,90 50,90', fill: 'acc2' }, { pts: '50,50 70,30 90,50 70,70', fill: 'ink' },
        { pts: '70,30 90,10 90,50', fill: 'acc' }, { pts: '30,70 50,50 70,70', fill: 'acc' },
        { pts: '10,90 30,70 70,70 50,90', fill: 'ink' },
      ] };
    },
    // Specials: they are not a polygon but a way of placing the n triangles.
    scatter: function () { return { special: 'scatter', fill: ['tangerine', 'tangerine2', 'plum2', 'lilac'] }; },
    point: function () { return { special: 'point', fill: ['tangerine'], strokeWidth: 0 }; },
  };

  function parsePoints(s) {
    var nums = String(s).trim().split(/[\s,]+/).filter(Boolean).map(Number), out = [];
    for (var i = 0; i + 1 < nums.length; i += 2) out.push([nums[i], nums[i + 1]]);
    return out;
  }

  // An SVG path's outlines (M L H V C Q Z, absolute and relative); curves are flattened.
  function parsePath(d) {
    var tok = String(d).match(/[MmLlHhVvCcQqZz]|-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?/g) || [];
    var polys = [], cur = [], x = 0, y = 0, sx = 0, sy = 0, cmd = '', i = 0;
    function num() { return parseFloat(tok[i++]); }
    function close() { if (cur.length > 2) polys.push(cur); cur = []; }
    while (i < tok.length) {
      if (/[A-Za-z]/.test(tok[i])) cmd = tok[i++];
      var rel = cmd === cmd.toLowerCase(), C = cmd.toUpperCase();
      var ox = rel ? x : 0, oy = rel ? y : 0;
      if (C === 'Z') { close(); x = sx; y = sy; continue; }
      if (C === 'M') { close(); x = ox + num(); y = oy + num(); sx = x; sy = y; cur.push([x, y]); cmd = rel ? 'l' : 'L'; continue; }
      if (C === 'L') { x = ox + num(); y = oy + num(); cur.push([x, y]); continue; }
      if (C === 'H') { x = ox + num(); cur.push([x, y]); continue; }
      if (C === 'V') { y = oy + num(); cur.push([x, y]); continue; }
      if (C === 'C' || C === 'Q') {
        var c1x = ox + num(), c1y = oy + num(), c2x, c2y;
        if (C === 'C') { c2x = ox + num(); c2y = oy + num(); }
        var ex = ox + num(), ey = oy + num();
        for (var s = 1; s <= 8; s++) {
          var t = s / 8, u = 1 - t;
          if (C === 'Q') cur.push([u * u * x + 2 * u * t * c1x + t * t * ex, u * u * y + 2 * u * t * c1y + t * t * ey]);
          else cur.push([
            u * u * u * x + 3 * u * u * t * c1x + 3 * u * t * t * c2x + t * t * t * ex,
            u * u * u * y + 3 * u * u * t * c1y + 3 * u * t * t * c2y + t * t * t * ey,
          ]);
        }
        x = ex; y = ey; continue;
      }
      i++; // unsupported command: skip a token rather than loop
    }
    close();
    return polys;
  }

  // <polygon>, <path>, <rect> and <circle> of an SVG text, with their fills. "file.svg#id" keeps one symbol or group.
  function parseSvg(svg, id) {
    var text = String(svg);
    if (id) {
      var at = text.indexOf('id="' + id + '"');
      if (at < 0) throw new Error('No element with id "' + id + '" in the SVG');
      var end = text.slice(at).search(/<\/(symbol|g|svg)>/);
      text = text.slice(at, end < 0 ? undefined : at + end);
    }
    function attr(tag, name) { var m = new RegExp('\\s' + name + '="([^"]*)"').exec(tag); return m ? m[1] : null; }
    var polys = [], re = /<(polygon|polyline|path|rect|circle|ellipse)\b[^>]*>/g, m;
    while ((m = re.exec(text))) {
      var tag = m[0], fill = attr(tag, 'fill');
      if (fill === 'none') continue;
      var list;
      if (m[1] === 'path') list = parsePath(attr(tag, 'd') || '');
      else if (m[1] === 'rect') {
        var rx = +attr(tag, 'x') || 0, ry = +attr(tag, 'y') || 0, w = +attr(tag, 'width'), h = +attr(tag, 'height');
        list = [[[rx, ry], [rx + w, ry], [rx + w, ry + h], [rx, ry + h]]];
      } else if (m[1] === 'circle' || m[1] === 'ellipse') {
        var cx = +attr(tag, 'cx') || 0, cy = +attr(tag, 'cy') || 0;
        var r1 = +(attr(tag, 'r') || attr(tag, 'rx')), r2 = +(attr(tag, 'r') || attr(tag, 'ry'));
        list = [regular(24, 1, 0).map(function (p) { return [cx + p[0] * r1, cy + p[1] * r2]; })];
      } else list = [parsePoints(attr(tag, 'points') || '')];
      list.forEach(function (pts) { polys.push({ pts: pts, fill: fill || undefined }); });
    }
    if (!polys.length) throw new Error('No filled polygon, path, rect or circle found in the SVG');
    return polys;
  }

  function toPolys(item) {
    if (typeof item === 'string') {
      if (/^\s*[Mm]/.test(item)) return parsePath(item).map(function (pts) { return { pts: pts }; });
      return [{ pts: parsePoints(item) }];
    }
    if (Array.isArray(item)) return [{ pts: item }];
    var fill = item.fill, stroke = item.stroke;
    var src = item.path ? parsePath(item.path) : [typeof item.points === 'string' ? parsePoints(item.points) : item.points || item.pts];
    return src.map(function (pts) { return { pts: pts, fill: fill, stroke: stroke, whole: !!item.whole }; });
  }

  // A shape as given (a name, an SVG path, SVG markup, or an object) into its parts.
  function resolveShape(spec, n) {
    if (typeof spec === 'string') {
      var s = spec.trim();
      if (BUILTINS[s]) spec = { shape: s };
      else if (/^[Mm][\s\d.-]/.test(s)) spec = { path: s };
      else if (/<(svg|polygon|path|rect|circle)/.test(s)) spec = { svg: s };
      else throw new Error('Unknown shape "' + s + '": use one of ' + Object.keys(BUILTINS).join(', ') + ', an SVG path ("M0 0 L10 0 L5 8 Z") or SVG markup');
    }
    spec = spec || {};
    if (spec.shape && !BUILTINS[spec.shape]) throw new Error('Unknown shape "' + spec.shape + '": use one of ' + Object.keys(BUILTINS).join(', '));
    var base = spec.shape ? BUILTINS[spec.shape](n) : { polys: [] };
    var polys = (base.polys || []).map(function (p) {
      return { pts: typeof p.pts === 'string' ? parsePoints(p.pts) : p.pts, fill: p.fill, stroke: p.stroke, whole: !!p.whole };
    });
    (spec.polygons || []).forEach(function (it) { polys = polys.concat(toPolys(it)); });
    if (spec.path) polys = polys.concat(toPolys(spec.path));
    if (spec.points) polys = polys.concat(toPolys(spec.points));
    if (spec.svg) polys = polys.concat(parseSvg(spec.svg, spec.svgId));
    if (!base.special && !polys.length) throw new Error('A shape needs a name, polygons, a path, points or svg');
    return {
      special: base.special || null,
      polys: polys,
      fill: colorList(spec.fill) || colorList(base.fill) || colorList(['tangerine', 'plum']),
      overrideFill: spec.fill != null && spec.fill !== '',
      stroke: spec.stroke != null ? parseColor(spec.stroke) : parseColor(base.stroke || 'cream'),
      strokeWidth: spec.strokeWidth != null ? +spec.strokeWidth : base.strokeWidth != null ? base.strokeWidth : 1.5,
      scale: spec.scale != null ? +spec.scale : 1,
      rotate: +spec.rotate || 0,
      x: +spec.x || 0,
      y: +spec.y || 0,
      size: spec.size != null ? +spec.size : 0.14,
      colorPick: spec.colorPick || null,
    };
  }

  // Fit the polygons in the unit box [-1, 1] (aspect kept), then the shape's own scale, rotation, offset.
  function fitPolys(shape) {
    var minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    shape.polys.forEach(function (p) { p.pts.forEach(function (q) {
      minX = Math.min(minX, q[0]); maxX = Math.max(maxX, q[0]); minY = Math.min(minY, q[1]); maxY = Math.max(maxY, q[1]);
    }); });
    var k = (2 / Math.max(maxX - minX, maxY - minY || 1e-9)) * shape.scale, cx = (minX + maxX) / 2, cy = (minY + maxY) / 2;
    var ang = (shape.rotate * Math.PI) / 180, cs = Math.cos(ang), sn = Math.sin(ang);
    shape.polys.forEach(function (p) {
      p.pts = p.pts.map(function (q) {
        var x = (q[0] - cx) * k, y = (q[1] - cy) * k;
        return [x * cs - y * sn + shape.x, x * sn + y * cs + shape.y];
      });
    });
  }

  function ccw(p) { return cross(p[0], p[1], p[2]) < 0 ? [p[0], p[2], p[1]] : p; }

  function shapeTriangles(shape) {
    var out = [];
    shape.polys.forEach(function (poly, piece) {
      earClip(poly.pts).forEach(function (p) { out.push({ p: p, piece: piece, whole: poly.whole, polyFill: poly.fill, polyStroke: poly.stroke }); });
    });
    return delaunayFlip(out);
  }

  function specialTriangles(shape, n, rand) {
    var out = [];
    for (var i = 0; i < n; i++) {
      if (shape.special === 'point') {
        var o = [shape.x, shape.y];
        out.push({ p: [o, o.slice(), o.slice()] });
        continue;
      }
      var r = Math.sqrt(rand()) * 0.95 * shape.scale, a = rand() * 2 * Math.PI;
      var c = [shape.x + r * Math.cos(a), shape.y + r * Math.sin(a)], rot = rand() * 2 * Math.PI, pts = [];
      for (var k = 0; k < 3; k++) {
        var aa = rot + (2 * Math.PI * k) / 3 + (rand() - 0.5) * 0.9, rr = shape.size * (0.5 + rand() * 0.7);
        pts.push([c[0] + rr * Math.cos(aa), c[1] + rr * Math.sin(aa)]);
      }
      out.push({ p: ccw(pts) });
    }
    return out;
  }

  function assignColors(tris, shape, pick, rand) {
    var list = shape.fill, mode = shape.colorPick || pick;
    tris.forEach(function (t, i) {
      if (t.polyFill && !shape.overrideFill) t.fill = parseColor(t.polyFill);
      else if (mode === 'cycle') t.fill = list[i % list.length];
      else if (mode === 'gradient') {
        var c = centroid(t.p), g = Math.max(0, Math.min(1, (c[0] + c[1] + 2) / 4)) * (list.length - 1);
        var j = Math.min(list.length - 2, Math.floor(g));
        t.fill = list.length === 1 ? list[0] : mix(list[j], list[j + 1], g - j, 'oklab', 0);
      } else t.fill = list[Math.floor(rand() * list.length)];
      t.stroke = t.polyStroke ? parseColor(t.polyStroke) : shape.stroke;
      t.sw = shape.strokeWidth;
    });
  }

  // ---------------------------------------------------------------- matching

  // Hungarian algorithm (minimum-cost perfect assignment); answer[i] = the target of source i.
  function hungarian(cost, n) {
    var INF = Infinity, u = new Float64Array(n + 1), v = new Float64Array(n + 1);
    var p = new Int32Array(n + 1), way = new Int32Array(n + 1);
    for (var i = 1; i <= n; i++) {
      p[0] = i;
      var j0 = 0, minv = new Float64Array(n + 1).fill(INF), used = new Uint8Array(n + 1);
      do {
        used[j0] = 1;
        var i0 = p[j0], delta = INF, j1 = 0;
        for (var j = 1; j <= n; j++) {
          if (used[j]) continue;
          var cur = cost[(i0 - 1) * n + (j - 1)] - u[i0] - v[j];
          if (cur < minv[j]) { minv[j] = cur; way[j] = j0; }
          if (minv[j] < delta) { delta = minv[j]; j1 = j; }
        }
        for (j = 0; j <= n; j++) {
          if (used[j]) { u[p[j]] += delta; v[j] -= delta; } else minv[j] -= delta;
        }
        j0 = j1;
      } while (p[j0] !== 0);
      do { var jj = way[j0]; p[j0] = p[jj]; j0 = jj; } while (j0);
    }
    var ans = new Int32Array(n);
    for (var k = 1; k <= n; k++) ans[p[k] - 1] = k - 1;
    return ans;
  }

  // Which triangle of the current shape goes to which of the next: answer[i] = the target of i.
  //   nearest: least total travel        farthest: most travel (everything crosses over)
  //   mirror / flip / turn: nearest to the left-right / top-bottom / half-turn mirror image (sides swap)
  //   angle, sorted-x, sorted-y, radius: paired in that order   inside-out: the centre goes to the rim
  //   random, index
  var MATCHES = ['nearest', 'farthest', 'mirror', 'flip', 'turn', 'angle', 'sorted-x', 'sorted-y', 'radius', 'inside-out', 'random', 'index'];
  function matchTriangles(A, B, mode, rand) {
    var n = A.length, idx = new Array(n), i;
    if (mode === 'index') { for (i = 0; i < n; i++) idx[i] = i; return idx; }
    if (mode === 'random') {
      for (i = 0; i < n; i++) idx[i] = i;
      for (i = n - 1; i > 0; i--) { var j = Math.floor(rand() * (i + 1)), t = idx[i]; idx[i] = idx[j]; idx[j] = t; }
      return idx;
    }
    var ca = A.map(function (t) { return centroid(t.p); }), cb = B.map(function (t) { return centroid(t.p); });
    function ang(c) { return Math.atan2(c[1], c[0]); }
    function rad(c) { return Math.hypot(c[0], c[1]); }
    function sortPair(fa, fb) {
      var sa = ca.map(function (_, k) { return k; }).sort(function (x, y) { return fa(ca[x]) - fa(ca[y]); });
      var sb = cb.map(function (_, k) { return k; }).sort(function (x, y) { return fb(cb[x]) - fb(cb[y]); });
      sa.forEach(function (ai, k) { idx[ai] = sb[k]; });
      return idx;
    }
    switch (mode) {
      case 'angle': return sortPair(ang, ang);
      case 'sorted-x': return sortPair(function (c) { return c[0] + c[1] * 0.01; }, function (c) { return c[0] + c[1] * 0.01; });
      case 'sorted-y': return sortPair(function (c) { return c[1] + c[0] * 0.01; }, function (c) { return c[1] + c[0] * 0.01; });
      case 'radius': return sortPair(rad, rad);
      case 'inside-out': return sortPair(rad, function (c) { return -rad(c); });
    }
    if (n > 350) return sortPair(ang, ang); // the assignment below is O(n³)
    var mirror = { mirror: [-1, 1], flip: [1, -1], turn: [-1, -1] }[mode] || [1, 1];
    var sign = mode === 'farthest' ? -1 : 1;
    var cost = new Float64Array(n * n);
    for (var a = 0; a < n; a++) {
      var p = [ca[a][0] * mirror[0], ca[a][1] * mirror[1]];
      for (var b = 0; b < n; b++) cost[a * n + b] = sign * d2(p, cb[b]);
    }
    return Array.from(hungarian(cost, n));
  }

  var ROTATIONS = [[0, 1, 2], [1, 2, 0], [2, 0, 1]];
  var PERMS = ROTATIONS.concat([[0, 2, 1], [2, 1, 0], [1, 0, 2]]);
  // The linear map taking triangle p onto q (about their centroids), split into a turn and a
  // stretch: A = R(theta) · S, S symmetric. Interpolating theta and S, rather than the points, moves a
  // triangle as a whole, never flips it, and reshapes it only by what the target needs.
  function rigidFit(p, q) {
    var u1x = p[1][0] - p[0][0], u1y = p[1][1] - p[0][1], u2x = p[2][0] - p[0][0], u2y = p[2][1] - p[0][1];
    var v1x = q[1][0] - q[0][0], v1y = q[1][1] - q[0][1], v2x = q[2][0] - q[0][0], v2y = q[2][1] - q[0][1];
    var det = u1x * u2y - u2x * u1y;
    if (Math.abs(det) < 1e-12) return null; // the triangle starts as a point or a line
    var i11 = u2y / det, i12 = -u2x / det, i21 = -u1y / det, i22 = u1x / det; // U⁻¹; A = V · U⁻¹
    var a = v1x * i11 + v2x * i21, b = v1x * i12 + v2x * i22, c = v1y * i11 + v2y * i21, d = v1y * i12 + v2y * i22;
    var theta = Math.atan2(c - b, a + d), cs = Math.cos(theta), sn = Math.sin(theta);
    var s11 = cs * a + sn * c, s12 = cs * b + sn * d, s21 = -sn * a + cs * c, s22 = -sn * b + cs * d; // S = R(-theta) · A
    var sym = (s12 + s21) / 2, dS = s11 * s22 - sym * sym, k = dS > 1e-12 ? Math.sqrt(dS) : 0;
    return { theta: theta, s11: s11, s12: sym, s22: s22, k: k };
  }
  // How much reshaping (size aside) and turning a pairing of corners asks for.
  function shapeCost(p, q) {
    var f = rigidFit(p, q);
    if (!f) return 0;
    if (f.k <= 0) return 1e9;
    var x = f.s11 / f.k - 1, y = f.s12 / f.k, z = f.s22 / f.k - 1;
    return x * x + 2 * y * y + z * z + 0.15 * f.theta * f.theta;
  }

  function matchVertices(p, q, mode, rand, rigid) {
    // Moved as a whole, a triangle can only take its target's corners in the same turning order.
    if (mode === 'random') {
      var set = rigid ? ROTATIONS : PERMS;
      return set[Math.floor(rand() * set.length)].map(function (k) { return q[k]; });
    }
    if (mode === 'shape' || rigid) {
      var bestP = ROTATIONS[0], bestC = Infinity;
      ROTATIONS.forEach(function (perm) {
        var c = shapeCost(p, perm.map(function (k) { return q[k]; }));
        if (c < bestC) { bestC = c; bestP = perm; }
      });
      return bestP.map(function (k) { return q[k]; });
    }
    var list = mode === 'nearest' ? PERMS : ROTATIONS, best = null, bestD = Infinity;
    list.forEach(function (perm) {
      var s = d2(p[0], q[perm[0]]) + d2(p[1], q[perm[1]]) + d2(p[2], q[perm[2]]);
      if (s < bestD) { bestD = s; best = perm; }
    });
    return best.map(function (k) { return q[k]; });
  }

  // ---------------------------------------------------------------- the morph

  var DEFAULTS = {
    from: 'bubble',
    to: 'tangram-bird',
    shapes: null,         // instead of from/to: a list of shapes visited in turn
    triangles: 40,        // how many triangles; raised if a shape needs more
    width: 400, height: 400,
    margin: 0.12,         // empty border, as a fraction of the half-size
    background: 'cream',
    backgroundTo: null,   // background on the other shapes; null keeps it
    fps: 25,              // GIF frame delays are in 1/100 s: keep it at 50 or less
    duration: 2.4,        // seconds of one leg (one shape to the next)
    holdStart: 0.8,       // seconds on the first shape
    holdEnd: 1.2,         // seconds on each other shape
    loop: 'pingpong',     // pingpong (there and back) | loop (round, back to the first) | once
    seed: 7,
    pattern: 'auto',      // how a leg moves: auto (one picked per leg), custom (the motion keys below),
                          // a name of PATTERNS, or a list of them, one per leg
    colorPick: 'random',  // how a shape's fill list colours its triangles: random | cycle | gradient
    motion: 'rigid',      // how a triangle's points travel:
                          //   rigid: the triangle moves as a whole, turning and reshaping evenly on the way
                          //   rigid-late: keeps its shape (only turns and grows) and reshapes on arrival
                          //   blend: between rigid and free, by rigidity
                          //   free: each point on its own path (triangles stretch, tear and flip)
    rigidity: 0.7,        // with blend: 1 is rigid, 0 is free
    // Motion keys: a pattern sets them; one given in the config wins over the pattern's.
    match: 'nearest',     // which triangle goes where: see MATCHES
    vertexMatch: 'rotate',// which point goes to which corner: rotate (no flipping) | shape (least reshaping) | nearest | random
                          // (the rigid motions always pair corners in turning order, by least reshaping unless random)
    stagger: 0.45,        // share of the leg over which starts are spread (0: all at once)
    staggerMode: 'radial',// random | radial | radial-in | x | y | angle | index | target-y | target-radial
    independence: 0.6,    // 0: a triangle's points leave together; 1: each point keeps its own time
    speedJitter: 0.3,     // 0: every point takes the same time; 1: some take far less
    easing: 'mixed',      // a name of EASINGS, or mixed (a random one per point)
    wander: 0.35,         // how far points curve off the straight line, in random directions
    scatter: 0.25,        // how far points fly outwards mid-way (negative: inwards)
    vortex: 0,            // how far points curve around the centre (negative: the other way)
    lift: 0,              // how high points rise mid-way (negative: they dip)
    swirl: 0,             // whole turns around the centre on the way
    spin: 0,              // with the rigid motions: whole turns each triangle makes on itself (way at random)
    flutter: 0.04,        // a shiver while moving
    // Not motion keys:
    wobble: 0.006,        // a breath while resting, so the shape is never quite still
    wobbleSpeed: 0.6,     // breaths per second
    colorSpace: 'oklab',  // oklab | oklch (hue the short way round, no muddy middle) | rgb
    hueSpin: 0,           // degrees the hue turns mid-way, then turns back
    via: null,            // a colour (or list) every fill passes through mid-way
    strokeVia: null,      // the same for outlines
  };
  var MOTION_KEYS = ['match', 'vertexMatch', 'stagger', 'staggerMode', 'independence', 'speedJitter', 'easing',
    'wander', 'scatter', 'vortex', 'lift', 'swirl', 'spin', 'flutter'];

  // Ways of moving: which triangle goes where, in what order, along what paths.
  var PATTERNS = {
    drift: { match: 'nearest', staggerMode: 'radial', stagger: 0.45, independence: 0.6, wander: 0.35, scatter: 0.25 },
    explode: { match: 'nearest', staggerMode: 'radial-in', stagger: 0.3, independence: 0.3, wander: 0.2, scatter: 1.1, easing: 'inOutCubic', flutter: 0.02 },
    implode: { match: 'turn', staggerMode: 'radial', stagger: 0.4, independence: 0.3, wander: 0.15, scatter: -0.7, easing: 'inOutQuint' },
    vortex: { match: 'angle', staggerMode: 'angle', stagger: 0.5, independence: 0.2, wander: 0.1, scatter: 0.1, vortex: 0.9, swirl: 1, easing: 'inOutSine' },
    swap: { match: 'mirror', staggerMode: 'x', stagger: 0.5, independence: 0.25, wander: 0.1, scatter: 0, lift: 0.7, easing: 'inOutCubic' },
    'inside-out': { match: 'inside-out', staggerMode: 'radial-in', stagger: 0.4, independence: 0.4, wander: 0.2, scatter: 0.4 },
    shuffle: { match: 'random', staggerMode: 'random', stagger: 0.5, independence: 0.9, wander: 0.6, scatter: 0.2, flutter: 0.06 },
    rain: { match: 'sorted-x', staggerMode: 'target-y', stagger: 0.65, independence: 0.15, wander: 0.05, scatter: 0, lift: 1.4, easing: 'outBounce', speedJitter: 0.2 },
    wave: { match: 'sorted-x', staggerMode: 'x', stagger: 0.7, independence: 0.1, wander: 0.1, scatter: 0, lift: 0.35, flutter: 0.12, easing: 'inOutSine' },
    cross: { match: 'farthest', staggerMode: 'random', stagger: 0.35, independence: 0.3, wander: 0.1, scatter: 0, easing: 'inOutQuint' },
    tumble: { match: 'nearest', vertexMatch: 'random', staggerMode: 'random', stagger: 0.5, independence: 1, wander: 0.3, scatter: 0.15, flutter: 0.1, speedJitter: 0.6, spin: 1 },
    zip: { match: 'sorted-y', staggerMode: 'y', stagger: 0.88, independence: 0, speedJitter: 0, wander: 0.15, scatter: 0.1, easing: 'outBack' },
  };

  function orderValue(mode, c, ct, i, n, rand) {
    switch (mode) {
      case 'radial': return Math.min(1, Math.hypot(c[0], c[1]) / 1.42);
      case 'radial-in': return 1 - Math.min(1, Math.hypot(c[0], c[1]) / 1.42);
      case 'x': return clamp01((c[0] + 1) / 2);
      case 'y': return clamp01((c[1] + 1) / 2);
      case 'angle': return (Math.atan2(c[1], c[0]) + Math.PI) / (2 * Math.PI);
      case 'index': return n > 1 ? i / (n - 1) : 0;
      case 'target-y': return clamp01(1 - (ct[1] + 1) / 2); // the bottom of the next shape fills first
      case 'target-radial': return Math.min(1, Math.hypot(ct[0], ct[1]) / 1.42);
      default: return rand();
    }
  }

  function clamp01(x) { return x < 0 ? 0 : x > 1 ? 1 : x; }

  // The patterns of the legs: one per leg, from cfg.pattern.
  function legPatterns(cfg, user, legs, rand) {
    var names = Object.keys(PATTERNS), list = [], p = cfg.pattern;
    for (var k = 0; k < legs; k++) {
      var name;
      if (Array.isArray(p)) name = p[k % p.length];
      else if (typeof p === 'string' && p.indexOf(',') > 0) { var parts = p.split(/\s*,\s*/); name = parts[k % parts.length]; }
      else name = p;
      if (name === 'auto') {
        var prev = list.length ? list[list.length - 1].name : null;
        do { name = names[Math.floor(rand() * names.length)]; } while (name === prev && names.length > 1);
      }
      if (name !== 'custom' && !PATTERNS[name]) throw new Error('Unknown pattern "' + name + '": use auto, custom or one of ' + names.join(', '));
      var leg = { name: name };
      MOTION_KEYS.forEach(function (key) {
        leg[key] = key in user ? user[key] : name !== 'custom' && key in PATTERNS[name] ? PATTERNS[name][key] : DEFAULTS[key];
      });
      list.push(leg);
    }
    return list;
  }

  function createMorph(userConfig) {
    var user = Object.assign({}, userConfig || {});
    var cfg = Object.assign({}, DEFAULTS, user);
    var warnings = [];
    var rand = rng(cfg.seed);
    var W = Math.max(8, Math.round(cfg.width)), H = Math.max(8, Math.round(cfg.height));
    var n0 = Math.max(1, Math.round(cfg.triangles));

    // The shapes, all cut into the same number of triangles.
    var specs = Array.isArray(cfg.shapes) && cfg.shapes.length >= 2 ? cfg.shapes : [cfg.from, cfg.to];
    var shapes = specs.map(function (s) { var r = resolveShape(s, n0); if (!r.special) fitPolys(r); return r; });
    var raw = shapes.map(function (s) { return s.special ? null : shapeTriangles(s); });
    var n = raw.reduce(function (m, t) { return Math.max(m, t ? t.length : 0); }, n0);
    if (n > n0) warnings.push('The shapes need at least ' + n + ' triangles; using ' + n + ' instead of ' + n0 + '.');
    var byPiece = function (x, y) { return (x.piece || 0) - (y.piece || 0); };
    var slots = shapes.map(function (s, k) {
      var t = raw[k] ? subdivide(raw[k], n) : specialTriangles(s, n, rand);
      t.sort(byPiece); // pieces are drawn in the order given (an eye over a face)
      t.forEach(function (x) { x.p = ccw(x.p); });
      assignColors(t, s, cfg.colorPick, rand);
      return t;
    });
    if (cfg.fps > 50) warnings.push('GIF players slow frames shorter than 2/100 s down: keep fps at 50 or less for a GIF.');

    // The legs: which shape follows which.
    var order = shapes.map(function (_, k) { return k; });
    if (cfg.loop === 'pingpong') order = order.concat(order.slice(0, -1).reverse());
    else if (cfg.loop === 'loop') order.push(0);
    var patterns = legPatterns(cfg, user, order.length - 1, rand);
    var via = colorList(cfg.via), strokeVia = colorList(cfg.strokeVia);
    var bg0 = parseColor(cfg.background), bg1 = cfg.backgroundTo ? parseColor(cfg.backgroundTo) : bg0;

    // Each triangle's state on the current shape: points, colours, and its slot (for drawing order).
    var cur = slots[0].map(function (t, i) { return { p: t.p, fill: t.fill, stroke: t.stroke, sw: t.sw, slot: i, whole: t.whole, piece: t.piece }; });
    var legs = [];
    for (var L = 0; L + 1 < order.length; L++) {
      var lc = patterns[L], target = slots[order[L + 1]];
      var map = matchTriangles(cur, target, lc.match, rand);
      var stagger = Math.max(0, Math.min(0.95, +lc.stagger)), ind = clamp01(+lc.independence), jit = clamp01(+lc.speedJitter);
      var swirl = Math.round(+lc.swirl || 0);
      var rigidMode = cfg.motion !== 'free', groups = {};
      var tris = cur.map(function (a, i) {
        var b = target[map[i]], q = matchVertices(a.p, b.p, lc.vertexMatch, rand, rigidMode);
        var ov = orderValue(lc.staggerMode, centroid(a.p), centroid(b.p), i, n, rand);
        var verts = a.p.map(function (p0, k) {
          var p1 = q[k], mid = [(p0[0] + p1[0]) / 2, (p0[1] + p1[1]) / 2];
          var dir = rand() * 2 * Math.PI, wr = lc.wander * (0.4 + rand() * 0.6);
          var ml = Math.hypot(mid[0], mid[1]), ox, oy;
          if (ml > 1e-6) { ox = mid[0] / ml; oy = mid[1] / ml; } else { var r0 = rand() * 2 * Math.PI; ox = Math.cos(r0); oy = Math.sin(r0); }
          var sc = lc.scatter * (0.5 + rand() * 0.5), vx = lc.vortex * (0.6 + rand() * 0.4) * Math.max(ml, 0.3);
          var lift = lc.lift * (0.7 + rand() * 0.6);
          return {
            p0: p0, p1: p1,
            c: [mid[0] + Math.cos(dir) * wr + ox * sc - oy * vx, mid[1] + Math.sin(dir) * wr + oy * sc + ox * vx - lift],
            delay: stagger * ((1 - ind) * ov + ind * rand()),
            dur: Math.max((1 - stagger) * (1 - jit * rand()), 1e-3),
            ease: EASINGS[lc.easing === 'mixed' ? MIXED[Math.floor(rand() * MIXED.length)] : lc.easing] || EASINGS.inOutCubic,
            fx: 1 + Math.floor(rand() * 3), fy: 1 + Math.floor(rand() * 3),
            phx: rand() * 2 * Math.PI, phy: rand() * 2 * Math.PI,
          };
        });
        // The triangle as a whole: its centre's path, its turn and stretch, its own timing.
        var rig = null, fit = rigidMode ? rigidFit(a.p, q) : null;
        if (fit) {
          var c0 = centroid(a.p), c1 = centroid(q), cm = [(c0[0] + c1[0]) / 2, (c0[1] + c1[1]) / 2];
          var dir = rand() * 2 * Math.PI, wr = lc.wander * (0.4 + rand() * 0.6), ml = Math.hypot(cm[0], cm[1]), ox, oy;
          if (ml > 1e-6) { ox = cm[0] / ml; oy = cm[1] / ml; } else { var r1 = rand() * 2 * Math.PI; ox = Math.cos(r1); oy = Math.sin(r1); }
          var sc = lc.scatter * (0.5 + rand() * 0.5), vx = lc.vortex * (0.6 + rand() * 0.4) * Math.max(ml, 0.3), lf = lc.lift * (0.7 + rand() * 0.6);
          rig = {
            c0: c0, c1: c1,
            cc: [cm[0] + Math.cos(dir) * wr + ox * sc - oy * vx, cm[1] + Math.sin(dir) * wr + oy * sc + ox * vx - lf],
            d: a.p.map(function (p) { return [p[0] - c0[0], p[1] - c0[1]]; }),
            fit: fit,
            spin: 2 * Math.PI * Math.round(+lc.spin || 0) * (rand() < 0.5 ? -1 : 1),
            delay: stagger * ((1 - ind) * ov + ind * rand()),
            dur: Math.max((1 - stagger) * (1 - jit * rand()), 1e-3),
            ease: EASINGS[lc.easing === 'mixed' ? MIXED[Math.floor(rand() * MIXED.length)] : lc.easing] || EASINGS.inOutCubic,
            fx: 1 + Math.floor(rand() * 3), fy: 1 + Math.floor(rand() * 3),
            phx: rand() * 2 * Math.PI, phy: rand() * 2 * Math.PI,
          };
          // The triangles of a whole piece (one that is never split, like a tail) travel as one: the
          // same timing, the same curve offset, no spin of their own.
          var gk = b.whole ? 'to' + b.piece : a.whole ? 'from' + a.piece : null;
          if (gk != null) {
            var grp = groups[gk];
            if (!grp) grp = groups[gk] = { off: [rig.cc[0] - cm[0], rig.cc[1] - cm[1]], delay: rig.delay, dur: rig.dur, ease: rig.ease, fx: rig.fx, fy: rig.fy, phx: rig.phx, phy: rig.phy };
            rig.cc = [cm[0] + grp.off[0], cm[1] + grp.off[1]];
            rig.delay = grp.delay; rig.dur = grp.dur; rig.ease = grp.ease; rig.spin = 0;
            rig.fx = grp.fx; rig.fy = grp.fy; rig.phx = grp.phx; rig.phy = grp.phy;
          }
        }
        return {
          verts: verts, rig: rig, z0: a.slot, z1: map[i],
          fill0: a.fill, fill1: b.fill, stroke0: a.stroke, stroke1: b.stroke, sw0: a.sw, sw1: b.sw,
          via: via ? via[Math.floor(rand() * via.length)] : null,
          strokeVia: strokeVia ? strokeVia[Math.floor(rand() * strokeVia.length)] : null,
        };
      });
      legs.push({
        pattern: lc, flutter: +lc.flutter || 0, swirl: swirl, tris: tris,
        bg0: order[L] === 0 ? bg0 : bg1, bg1: order[L + 1] === 0 ? bg0 : bg1,
      });
      cur = tris.map(function (tr, i) {
        var b = target[map[i]];
        return { p: tr.verts.map(function (v) { return v.p1; }), fill: tr.fill1, stroke: tr.stroke1, sw: tr.sw1, slot: map[i], whole: b.whole, piece: b.piece };
      });
    }

    // The timeline: a hold on each shape, then the leg that leaves it.
    var segs = [];
    legs.forEach(function (_, k) {
      segs.push({ leg: k, u: 0, len: k === 0 ? cfg.holdStart : cfg.holdEnd });
      segs.push({ leg: k, move: true, len: cfg.duration });
    });
    if (cfg.loop === 'once') segs.push({ leg: legs.length - 1, u: 1, len: cfg.holdEnd });
    var total = segs.reduce(function (s, g) { return s + g.len; }, 0);

    function phaseAt(t) {
      if (cfg.loop === 'once') t = Math.max(0, Math.min(t, total - 1e-9));
      else t = ((t % total) + total) % total;
      for (var k = 0; k < segs.length; k++) {
        var g = segs[k];
        if (t < g.len || k === segs.length - 1) return { leg: g.leg, u: g.move ? clamp01(t / (g.len || 1)) : g.u };
        t -= g.len;
      }
    }

    function stops(c0, cv, c1, e, spin) {
      if (!cv) return mix(c0, c1, e, cfg.colorSpace, spin);
      return e < 0.5 ? mix(c0, cv, e * 2, cfg.colorSpace, spin) : mix(cv, c1, e * 2 - 1, cfg.colorSpace, spin);
    }

    var R = (Math.min(W, H) / 2) * (1 - cfg.margin), unitPx = Math.min(W, H) / 400;
    // The resting breath depends on where a point is, not on which triangle it belongs to, so the
    // loop stays seamless when triangles come back to other places than they started from.
    var wk1 = Math.max(1, Math.round(total * cfg.wobbleSpeed)), wk2 = Math.max(1, Math.round(total * cfg.wobbleSpeed * 0.8));

    // A triangle moved as a whole at leg time u: its three points and its progress.
    function rigidPoints(r, u, fl, late) {
      var e = r.ease(clamp01((u - r.delay) / r.dur)), w1 = 1 - e, f = r.fit;
      var cx = w1 * w1 * r.c0[0] + 2 * w1 * e * r.cc[0] + e * e * r.c1[0];
      var cy = w1 * w1 * r.c0[1] + 2 * w1 * e * r.cc[1] + e * e * r.c1[1];
      if (fl) {
        var env = Math.sin(Math.PI * clamp01(e));
        cx += fl * env * Math.sin(2 * Math.PI * r.fx * e + r.phx);
        cy += fl * env * Math.cos(2 * Math.PI * r.fy * e + r.phy);
      }
      var s11, s12, s22;
      if (late && f.k > 0) {
        // Same shape, turning and growing, until the last stretch where it takes the target's shape.
        var g = (1 - e) + e * f.k, s = clamp01((e - 0.55) / 0.45);
        s = s * s * (3 - 2 * s);
        s11 = g * ((1 - s) + (s * f.s11) / f.k); s12 = (g * s * f.s12) / f.k; s22 = g * ((1 - s) + (s * f.s22) / f.k);
      } else {
        s11 = w1 + e * f.s11; s12 = e * f.s12; s22 = w1 + e * f.s22;
      }
      var th = (f.theta + r.spin) * e, cs = Math.cos(th), sn = Math.sin(th), p = new Array(3);
      for (var k = 0; k < 3; k++) {
        var dx = r.d[k][0], dy = r.d[k][1];
        var sx = s11 * dx + s12 * dy, sy = s12 * dx + s22 * dy;
        p[k] = [cx + cs * sx - sn * sy, cy + sn * sx + cs * sy];
      }
      return { p: p, e: e };
    }

    function frameAt(t) {
      var ph = phaseAt(t), leg = legs[ph.leg], T = total > 0 ? (((t % total) + total) % total) / total : 0;
      var tris = leg.tris, out = new Array(tris.length), fl = leg.flutter, swirl = leg.swirl;
      var mode = cfg.motion, rigidity = mode === 'blend' ? clamp01(+cfg.rigidity) : 1;
      for (var i = 0; i < tris.length; i++) {
        var tr = tris[i], pts = new Array(6), esum = 0;
        var rp = tr.rig && mode !== 'free' ? rigidPoints(tr.rig, ph.u, fl, mode === 'rigid-late') : null;
        for (var k = 0; k < 3; k++) {
          var v = tr.verts[k];
          var e = v.ease(clamp01((ph.u - v.delay) / v.dur)), w1 = 1 - e;
          var x = w1 * w1 * v.p0[0] + 2 * w1 * e * v.c[0] + e * e * v.p1[0];
          var y = w1 * w1 * v.p0[1] + 2 * w1 * e * v.c[1] + e * e * v.p1[1];
          if (fl) {
            var env = Math.sin(Math.PI * clamp01(e));
            x += fl * env * Math.sin(2 * Math.PI * v.fx * e + v.phx);
            y += fl * env * Math.cos(2 * Math.PI * v.fy * e + v.phy);
          }
          if (rp) {
            if (rigidity >= 1) { x = rp.p[k][0]; y = rp.p[k][1]; e = rp.e; }
            else {
              x = rigidity * rp.p[k][0] + (1 - rigidity) * x; y = rigidity * rp.p[k][1] + (1 - rigidity) * y;
              e = rigidity * rp.e + (1 - rigidity) * e;
            }
          }
          if (swirl) {
            var ang = 2 * Math.PI * swirl * e, cs = Math.cos(ang), sn = Math.sin(ang), x2 = x * cs - y * sn;
            y = x * sn + y * cs; x = x2;
          }
          if (cfg.wobble) {
            var wx = x, wy = y;
            x += cfg.wobble * Math.sin(2 * Math.PI * wk1 * T + 5.1 * wx + 3.7 * wy);
            y += cfg.wobble * Math.cos(2 * Math.PI * wk2 * T + 4.3 * wx - 2.9 * wy);
          }
          pts[k * 2] = W / 2 + x * R;
          pts[k * 2 + 1] = H / 2 + y * R;
          esum += clamp01(e);
        }
        var ce = esum / 3, spin = cfg.hueSpin ? cfg.hueSpin * Math.sin(Math.PI * ce) : 0;
        out[i] = {
          id: i, p: pts, z: tr.z0 + (tr.z1 - tr.z0) * ce,
          fill: stops(tr.fill0, tr.via, tr.fill1, ce, spin),
          stroke: stops(tr.stroke0, tr.strokeVia, tr.stroke1, ce, spin),
          sw: (tr.sw0 + (tr.sw1 - tr.sw0) * ce) * unitPx,
        };
      }
      // Drawing order goes from the shape left's to the next one's along with each triangle.
      out.sort(function (a, b) { return a.z - b.z; });
      return { background: mix(leg.bg0, leg.bg1, EASINGS.inOutSine(ph.u), cfg.colorSpace, 0), tris: out, leg: ph.leg, pattern: leg.pattern.name };
    }

    var frameCount = Math.max(1, Math.round(total * cfg.fps));
    return {
      config: cfg, width: W, height: H, count: n, fps: cfg.fps, duration: total, frameCount: frameCount,
      patterns: patterns.map(function (p) { return p.name; }),
      warnings: warnings,
      frameAt: frameAt,
      frame: function (i) { return frameAt(i / cfg.fps); },
    };
  }

  // ---------------------------------------------------------------- canvas

  function drawFrame(ctx, frame, width, height) {
    ctx.clearRect(0, 0, width, height);
    if (frame.background[3] > 0) { ctx.fillStyle = toCss(frame.background); ctx.fillRect(0, 0, width, height); }
    ctx.lineJoin = 'round';
    for (var i = 0; i < frame.tris.length; i++) {
      var t = frame.tris[i], p = t.p;
      ctx.beginPath();
      ctx.moveTo(p[0], p[1]); ctx.lineTo(p[2], p[3]); ctx.lineTo(p[4], p[5]); ctx.closePath();
      if (t.fill[3] > 0) { ctx.fillStyle = toCss(t.fill); ctx.fill(); }
      if (t.stroke[3] > 0 && t.sw > 0.05) { ctx.strokeStyle = toCss(t.stroke); ctx.lineWidth = t.sw; ctx.stroke(); }
    }
  }

  // Animate a canvas; returns { play, pause, seek(seconds), time(), morph, stop }.
  function play(canvas, config) {
    var morph = createMorph(config), ctx = canvas.getContext('2d');
    var dpr = (typeof window !== 'undefined' && window.devicePixelRatio) || 1;
    canvas.width = morph.width * dpr; canvas.height = morph.height * dpr;
    canvas.style.width = morph.width + 'px'; canvas.style.height = morph.height + 'px';
    var t = 0, last = null, running = true, raf = 0, onTick = null;
    function render() {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      drawFrame(ctx, morph.frameAt(t), morph.width, morph.height);
      if (onTick) onTick(t);
    }
    function tick(now) {
      if (last != null && running) t += (now - last) / 1000;
      if (morph.config.loop === 'once' && t > morph.duration) t = morph.duration;
      last = now; render(); raf = requestAnimationFrame(tick);
    }
    raf = requestAnimationFrame(tick);
    return {
      morph: morph,
      play: function () { running = true; },
      pause: function () { running = false; },
      playing: function () { return running; },
      seek: function (s) { t = s; render(); },
      time: function () { return t; },
      onTick: function (f) { onTick = f; },
      stop: function () { cancelAnimationFrame(raf); },
    };
  }

  return {
    createMorph: createMorph, drawFrame: drawFrame, play: play,
    DEFAULTS: DEFAULTS, PATTERNS: PATTERNS, MATCHES: MATCHES, MOTION_KEYS: MOTION_KEYS, SHAPES: Object.keys(BUILTINS), EASINGS: Object.keys(EASINGS).concat(['mixed']),
    PALETTE: NAMED, parseColor: parseColor, mix: mix, earClip: earClip, EASING_FUNCTIONS: EASINGS, toCss: toCss, parsePath: parsePath, parseSvg: parseSvg,
  };
});
