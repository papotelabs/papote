/* A bending-mesh morph: the tangram square and the bubble "o" are two poses of ONE triangle mesh,
 * so the triangles stay joined the whole way, like a sheet that bends (as in compatible-triangulation
 * morphing, Alexa et al. 2000), instead of flying apart.
 *
 * The mesh is polar around the ring's centre: RAYS rays × 3 rings of points (inner, middle, outer).
 *   on the "o":      the rings sit at the ring's inner radius, halfway, and its outer radius;
 *   on the square:   the inner points all sit at the centre, the outer ones on the square's edge
 *                    (rays every 22.5°, so the corners are points), the middle ones halfway.
 * Each point only slides along its own ray, and the rings never pass each other (inner ≤ 8 < 9.5 ≤
 * middle ≤ 13.5 < 19 ≤ outer), so no triangle can flip or cross another, whatever each point's timing:
 * the hole opens from the centre. The tail is its own small mesh, behind everything, that grows out of
 * the square's edge at the bottom left; its outline is its own colour, which hides the seams.
 *
 * The motion is a wave: each point leaves a little after the one to its left, all on one ease-in-out.
 * Colours change in OKLCH (no muddy middle). The result has the shape of createMorph's (frameAt,
 * duration, config…), so svg.js, raster.js and drawFrame use it as they are.
 *
 *   var m = require('./mesh-morph.js').createMeshMorph({ strokeWidth: 3, stagger: 0.3 });
 *   node tools/triangle-morph/mesh-morph.js out.gif [size]
 */
'use strict';
var path = require('path');
var fs = require('fs');
var T = require('./morph.js');

var CX = 33, CY = 30, RI = 8, RO = 19;            // the ring of the mockup's #om symbol
var RAYS = 16;
// Proposition 1's curved tail, its points on the curves (see examples/bubble-o.json).
var TAIL = [[19, 33], [15.15, 36.5], [15.18, 42.07], [14.66, 47.43], [13.6, 52.6], [13.9, 54.35], [15.6, 54.4],
  [19.21, 51.72], [22.84, 49.53], [26.5, 47.85], [30, 42]];
var RING_FILLS = ['#FF7043', '#FF7E55', '#FF8A5C', '#FF6A3A'];
var TAIL_FILL = '#FF7E55';
var LIGHT = ['#FFF8F1', '#FFE3D6', '#FFD2BF'];

function inPoly(pt, poly) {
  var inside = false;
  for (var i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    var a = poly[i], b = poly[j];
    if ((a[1] > pt[1]) !== (b[1] > pt[1]) && pt[0] < ((b[0] - a[0]) * (pt[1] - a[1])) / (b[1] - a[1]) + a[0]) inside = !inside;
  }
  return inside;
}

function createMeshMorph(opts) {
  opts = opts || {};
  var size = opts.size || 400, margin = opts.margin != null ? opts.margin : 0.06;
  var hold0 = opts.holdStart != null ? opts.holdStart : 1, dur = opts.duration != null ? opts.duration : 1.5;
  var hold1 = opts.holdEnd != null ? opts.holdEnd : 1.8, stagger = opts.stagger != null ? opts.stagger : 0.3;
  var ease = T.EASING_FUNCTIONS[opts.easing || 'inOutCubic'];
  var gap = T.parseColor(opts.gap || 'cream'), sw = opts.strokeWidth != null ? opts.strokeWidth : 1.5;
  var tangram = JSON.parse(fs.readFileSync(path.join(__dirname, 'examples', 'tangram-square.json'), 'utf8')).polygons
    .map(function (p) { return { fill: T.parseColor(p.fill), pts: p.points.trim().split(/\s+/).map(function (q) { return q.split(',').map(Number); }) }; });

  // Points: [source x, y, target x, y], in the "o"'s units.
  var V = [];
  function add(sx, sy, tx, ty) { V.push([sx, sy, tx, ty]); return V.length - 1; }
  function squareR(th) { return RO / Math.max(Math.abs(Math.cos(th)), Math.abs(Math.sin(th))); }
  var grid = [];
  for (var k = 0; k < RAYS; k++) {
    var th = (2 * Math.PI * k) / RAYS, c = Math.cos(th), s = Math.sin(th), rs = squareR(th);
    grid.push([0, 0.5, 1].map(function (f) {
      return add(CX + c * rs * f, CY + s * rs * f, CX + c * (RI + (RO - RI) * f), CY + s * (RI + (RO - RI) * f));
    }));
  }
  // The tail: each point starts on the square's edge, on the ray through where it ends.
  var tailIdx = TAIL.map(function (p) {
    var th = Math.atan2(p[1] - CY, p[0] - CX), rs = squareR(th) * 0.97;
    return add(CX + Math.cos(th) * rs, CY + Math.sin(th) * rs, p[0], p[1]);
  });

  // Triangles, the tail's first (drawn behind).
  var F = [];
  T.earClip(TAIL).forEach(function (t) {
    F.push({ v: t.map(function (q) { return tailIdx[TAIL.findIndex(function (p) { return p[0] === q[0] && p[1] === q[1]; })]; }), tail: true });
  });
  for (k = 0; k < RAYS; k++) {
    var k2 = (k + 1) % RAYS;
    for (var j = 0; j < 2; j++) {
      var a = grid[k][j], b = grid[k2][j], cc = grid[k2][j + 1], d = grid[k][j + 1];
      F.push({ v: [a, b, cc], ring: (k + j) % 4 }, { v: [a, cc, d], ring: (k + j + 1) % 4 });
    }
  }

  // Fit both poses in the canvas.
  var minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  V.forEach(function (p) {
    minX = Math.min(minX, p[0], p[2]); maxX = Math.max(maxX, p[0], p[2]);
    minY = Math.min(minY, p[1], p[3]); maxY = Math.max(maxY, p[1], p[3]);
  });
  var scale = (size * (1 - 2 * margin)) / Math.max(maxX - minX, maxY - minY);
  var ox = size / 2 - ((minX + maxX) / 2) * scale, oy = size / 2 - ((minY + maxY) / 2) * scale;
  V = V.map(function (p) { return [p[0] * scale + ox, p[1] * scale + oy, p[2] * scale + ox, p[3] * scale + oy]; });

  // The wave: a point's delay grows with its x on the "o".
  var delay = V.map(function (p) { return (stagger * (p[2] - (minX * scale + ox))) / ((maxX - minX) * scale); });

  // Colours: on the square, the tangram piece under the triangle; on the "o", its shade.
  F.forEach(function (f) {
    var sx = 0, sy = 0;
    f.v.forEach(function (i) { sx += V[i][0] / 3; sy += V[i][1] / 3; });
    // back to the tangram's 10..90 box: the square spans CX ± RO
    var tx = 50 + (((sx - ox) / scale - CX) / RO) * 40, ty = 50 + (((sy - oy) / scale - CY) / RO) * 40;
    var piece = tangram.filter(function (p) { return inPoly([tx, ty], p.pts); })[0] || tangram[0];
    f.fill0 = f.tail ? T.parseColor(TAIL_FILL) : piece.fill;
    f.fill1 = T.parseColor(f.tail ? TAIL_FILL : RING_FILLS[f.ring]);
    if (opts.light) { // creams, for a tangerine tile
      f.fill0 = T.parseColor(LIGHT[f.tail ? 1 : tangram.indexOf(piece) % LIGHT.length]);
      f.fill1 = T.parseColor(LIGHT[f.tail ? 1 : f.ring % LIGHT.length]);
    }
  });

  var total = hold0 + dur + hold1 + dur;
  function phase(t) {
    t = ((t % total) + total) % total;
    if (t < hold0) return 0;
    if (t < hold0 + dur) return (t - hold0) / dur;
    if (t < hold0 + dur + hold1) return 1;
    return { back: (t - hold0 - dur - hold1) / dur };
  }

  function frameAt(t) {
    var ph = phase(t), back = typeof ph === 'object', u = back ? ph.back : ph;
    var e = V.map(function (_, i) {
      var x = ease(Math.max(0, Math.min(1, (u - delay[i]) / (1 - stagger))));
      return back ? 1 - x : x;
    });
    var P = V.map(function (p, i) { return [p[0] + (p[2] - p[0]) * e[i], p[1] + (p[3] - p[1]) * e[i]]; });
    var tris = F.map(function (f, id) {
      var ce = (e[f.v[0]] + e[f.v[1]] + e[f.v[2]]) / 3, fill = T.mix(f.fill0, f.fill1, ce, 'oklch', 0);
      return {
        id: id, z: id,
        p: [P[f.v[0]][0], P[f.v[0]][1], P[f.v[1]][0], P[f.v[1]][1], P[f.v[2]][0], P[f.v[2]][1]],
        fill: fill,
        // the tail's outline is its own colour (no seams), and grows with it
        stroke: f.tail ? fill : gap, ownStroke: !!f.tail,
        sw: f.tail ? sw * ce : sw,
      };
    });
    return { background: T.parseColor(opts.background || 'transparent'), tris: tris, seals: [] };
  }

  var fps = opts.fps || 25;
  return {
    config: { holdStart: hold0, duration: dur, loop: 'pingpong' },
    width: size, height: size, count: F.length, fps: fps, duration: total,
    frameCount: Math.round(total * fps), patterns: ['wave (mesh)', 'wave (mesh)'], warnings: [],
    frameAt: frameAt, frame: function (i) { return frameAt(i / fps); },
  };
}

module.exports = { createMeshMorph: createMeshMorph };

if (require.main === module) {
  var out = process.argv[2] || 'mesh-morph.gif', px = +process.argv[3] || 300;
  var raster = require('./raster.js'), G = require('./gif.js');
  var m = createMeshMorph({ background: 'cream', strokeWidth: (1.1 * 400) / px });
  var gif = new G.GifWriter(px, px, { loop: 0 }), surf = null;
  for (var i = 0; i < m.frameCount; i++) {
    var f = m.frame(i), k = px / m.width;
    f.tris.forEach(function (t) { t.p = t.p.map(function (v) { return v * k; }); t.sw *= k; });
    var r = raster.renderFrame(f, px, px, 3, surf); surf = r.surface;
    gif.addFrame(r.pixels, G.frameDelay(i, m.fps));
  }
  fs.writeFileSync(out, gif.finish());
  console.log(out + ': ' + m.count + ' triangles, ' + m.frameCount + ' frames, ' + m.duration.toFixed(1) + ' s');
}
