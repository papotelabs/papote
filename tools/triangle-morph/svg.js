/* A morph as an animated SVG that needs no script: one <polygon> per triangle, its points and
 * fill driven by SVG's own <animate> (SMIL), sampled from the engine and thinned to the keyframes a
 * straight interpolation cannot rebuild. Works inline in HTML (mockups, docs) and as an .svg file.
 *
 *   toAnimatedSvg(morph, { sampleFps: 20, tolerance: 0.5, gap: 'var(--logo-gap, #FFF8F1)' })
 *   toStillSvg(morph, seconds, { gap })
 *
 * Outlines take `gap` (a colour or a CSS var(), so the page sets it to its background).
 * SVG cannot reorder elements over time: triangles are layered as at the rest after the first leg,
 * the target shape's order, which is right as long as the base shape has no overlapping pieces.
 */
'use strict';

// Coordinates keep one decimal, or none with opts.integers (enough for a mark shown under ~130 px).
var SCALE = 10;
function num(v) { return (Math.round(v * SCALE) / SCALE).toString(); }
function hex(c) {
  var h = function (v) { var s = Math.round(Math.max(0, Math.min(255, v))).toString(16); return s.length < 2 ? '0' + s : s; };
  return '#' + h(c[0]) + h(c[1]) + h(c[2]);
}

// Keep the samples a straight line between kept neighbours cannot rebuild within tol (greedy).
function thin(times, values, dist, tol) {
  var keep = [0], n = values.length, a = 0;
  for (var i = 1; i < n - 1; i++) {
    var ok = true;
    // Would a line from the last kept sample to i + 1 rebuild every sample between them?
    for (var j = a + 1; j <= i && ok; j++) {
      var f = (times[j] - times[a]) / (times[i + 1] - times[a]);
      if (dist(values[j], values[a], values[i + 1], f) > tol) ok = false;
    }
    if (!ok) { keep.push(i); a = i; }
  }
  if (n > 1) keep.push(n - 1);
  return keep;
}

function pointDist(v, a, b, f) {
  var m = 0;
  for (var k = 0; k < 6; k++) m = Math.max(m, Math.abs(v[k] - (a[k] + (b[k] - a[k]) * f)));
  return m;
}
function colorDist(v, a, b, f) {
  var m = 0;
  for (var k = 0; k < 3; k++) m = Math.max(m, Math.abs(v[k] - (a[k] + (b[k] - a[k]) * f)));
  return m;
}

// opts.symbol: write a <symbol id="…"> to <use>, instead of a whole <svg>.
function svgOpen(morph, opts, extra) {
  var label = opts.label || 'Papote', g = '<g stroke="' + (opts.gap || 'var(--logo-gap, #FFF8F1)') + '" stroke-linejoin="round">';
  if (opts.symbol) return '<symbol id="' + opts.symbol + '" viewBox="0 0 ' + morph.width + ' ' + morph.height + '">' + g;
  return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ' + morph.width + ' ' + morph.height + '"' +
    (opts.size ? ' width="' + opts.size + '" height="' + opts.size + '"' : '') +
    ' role="img" aria-label="' + label + '"' + (extra || '') + '>' +
    '<g stroke="' + (opts.gap || 'var(--logo-gap, #FFF8F1)') + '" stroke-linejoin="round">';
}

// The layering at the first shape reached after the start: the target's order.
// Outline widths are taken there too (a piece drawn without outline, like an eye, keeps none).
function layerOrder(morph) {
  var c = morph.config, t = c.holdStart + c.duration + 1e-3;
  return morph.frameAt(t).tris.map(function (x) { return { id: x.id, sw: x.stroke[3] > 0 ? x.sw : 0, own: !!x.ownStroke }; });
}

function toAnimatedSvg(morph, opts) {
  opts = opts || {};
  SCALE = opts.integers ? 1 : 10;
  var fps = opts.sampleFps || 20, tol = opts.tolerance != null ? opts.tolerance : 0.5;
  var total = morph.duration, steps = Math.max(2, Math.round(total * fps));
  var times = [], pts = [], fills = [], strokes = [], sws = [];
  for (var s = 0; s <= steps; s++) {
    var t = (s / steps) * total, f = morph.frameAt(s === steps ? total - 1e-6 : t);
    times.push(s / steps);
    var byId = [];
    f.tris.forEach(function (x) { byId[x.id] = x; });
    byId.forEach(function (x, id) {
      (pts[id] = pts[id] || []).push(x.p);
      (fills[id] = fills[id] || []).push([x.fill[0], x.fill[1], x.fill[2], x.fill[3]]);
      (strokes[id] = strokes[id] || []).push([x.stroke[0], x.stroke[1], x.stroke[2], x.stroke[3]]);
      (sws[id] = sws[id] || []).push(x.stroke[3] > 0 ? x.sw : 0);
    });
  }
  var dur = num(total) + 's', out = [svgOpen(morph, opts)];
  layerOrder(morph).forEach(function (layer) {
    var id = layer.id, P = pts[id], F = fills[id];
    var kp = thin(times, P, pointDist, tol), kf = thin(times, F, colorDist, 2);
    var sw = layer.sw;
    var pstr = function (p) { return num(p[0]) + ',' + num(p[1]) + ' ' + num(p[2]) + ',' + num(p[3]) + ' ' + num(p[4]) + ',' + num(p[5]); };
    var el = '<polygon points="' + pstr(P[0]) + '" fill="' + hex(F[0]) + '" stroke-width="' + num(sw) + '">';
    if (kp.length > 2 || pstr(P[0]) !== pstr(P[P.length - 1])) {
      el += '<animate attributeName="points" dur="' + dur + '" repeatCount="indefinite" keyTimes="' +
        kp.map(function (i) { return +times[i].toFixed(4); }).join(';') + '" values="' +
        kp.map(function (i) { return pstr(P[i]); }).join(';') + '"/>';
    }
    var fv = kf.map(function (i) { return hex(F[i]); });
    if (fv.some(function (v) { return v !== fv[0]; })) {
      el += '<animate attributeName="fill" dur="' + dur + '" repeatCount="indefinite" keyTimes="' +
        kf.map(function (i) { return +times[i].toFixed(4); }).join(';') + '" values="' + fv.join(';') + '"/>';
    }
    // A triangle with an outline of its own colour (not the gap's), and outlines whose width changes.
    if (layer.own) {
      var S = strokes[id], ks = thin(times, S, colorDist, 2), sv = ks.map(function (i) { return hex(S[i]); });
      el = el.replace('<polygon ', '<polygon stroke="' + sv[0] + '" ');
      if (sv.some(function (x) { return x !== sv[0]; })) {
        el += '<animate attributeName="stroke" dur="' + dur + '" repeatCount="indefinite" keyTimes="' +
          ks.map(function (i) { return +times[i].toFixed(4); }).join(';') + '" values="' + sv.join(';') + '"/>';
      }
    }
    var SW = sws[id].map(function (w) { return [w, 0, 0]; }), kw = thin(times, SW, colorDist, 0.05);
    var wv = kw.map(function (i) { return num(sws[id][i]); });
    if (wv.some(function (x) { return x !== wv[0]; })) {
      el += '<animate attributeName="stroke-width" dur="' + dur + '" repeatCount="indefinite" keyTimes="' +
        kw.map(function (i) { return +times[i].toFixed(4); }).join(';') + '" values="' + wv.join(';') + '"/>';
    }
    out.push(el + '</polygon>');
  });
  out.push(opts.symbol ? '</g></symbol>' : '</g></svg>');
  return out.join('\n');
}

function toStillSvg(morph, seconds, opts) {
  opts = opts || {};
  SCALE = opts.integers ? 1 : 10;
  var f = morph.frameAt(seconds), out = [svgOpen(morph, opts)];
  f.tris.forEach(function (x) {
    var p = x.p;
    out.push('<polygon points="' + num(p[0]) + ',' + num(p[1]) + ' ' + num(p[2]) + ',' + num(p[3]) + ' ' + num(p[4]) + ',' + num(p[5]) +
      '" fill="' + hex(x.fill) + '" stroke-width="' + num(x.stroke[3] > 0 ? x.sw : 0) + '"/>');
  });
  out.push(opts.symbol ? '</g></symbol>' : '</g></svg>');
  return out.join('\n');
}

module.exports = { toAnimatedSvg: toAnimatedSvg, toStillSvg: toStillSvg };
