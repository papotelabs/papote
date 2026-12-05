/* Software rasterizer for the frames of morph.js, for Node where there is no canvas.
 * Supersampled (ss × ss samples per pixel), round-joined outlines, alpha blending.
 * renderFrame(frame, width, height, ss) → Uint8ClampedArray RGBA.
 */
'use strict';

function Surface(w, h) {
  this.w = w; this.h = h;
  this.rgb = new Float32Array(w * h * 3);
  this.mark = new Uint32Array(w * h); // which shape last painted a sample: no double blending
  this.gen = 0;
}

Surface.prototype.clear = function (c) {
  var a = c[3], r = c[0] * a + 255 * (1 - a), g = c[1] * a + 255 * (1 - a), b = c[2] * a + 255 * (1 - a);
  for (var i = 0; i < this.rgb.length; i += 3) { this.rgb[i] = r; this.rgb[i + 1] = g; this.rgb[i + 2] = b; }
};

// Paint one triangle into the current shape (gen): samples whose centre is inside.
Surface.prototype.tri = function (x0, y0, x1, y1, x2, y2, c) {
  var area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
  if (Math.abs(area) < 1e-9) return;
  if (area < 0) { var tx = x1, ty = y1; x1 = x2; y1 = y2; x2 = tx; y2 = ty; }
  var minX = Math.max(0, Math.floor(Math.min(x0, x1, x2))), maxX = Math.min(this.w - 1, Math.ceil(Math.max(x0, x1, x2)));
  var minY = Math.max(0, Math.floor(Math.min(y0, y1, y2))), maxY = Math.min(this.h - 1, Math.ceil(Math.max(y0, y1, y2)));
  var a = c[3], ia = 1 - a, cr = c[0] * a, cg = c[1] * a, cb = c[2] * a, gen = this.gen, rgb = this.rgb, mark = this.mark;
  for (var y = minY; y <= maxY; y++) {
    var py = y + 0.5;
    for (var x = minX; x <= maxX; x++) {
      var px = x + 0.5;
      if ((x1 - x0) * (py - y0) - (y1 - y0) * (px - x0) < 0) continue;
      if ((x2 - x1) * (py - y1) - (y2 - y1) * (px - x1) < 0) continue;
      if ((x0 - x2) * (py - y2) - (y0 - y2) * (px - x2) < 0) continue;
      var i = y * this.w + x;
      if (mark[i] === gen) continue;
      mark[i] = gen;
      var j = i * 3;
      rgb[j] = rgb[j] * ia + cr; rgb[j + 1] = rgb[j + 1] * ia + cg; rgb[j + 2] = rgb[j + 2] * ia + cb;
    }
  }
};

Surface.prototype.disk = function (cx, cy, r, c) {
  var minX = Math.max(0, Math.floor(cx - r)), maxX = Math.min(this.w - 1, Math.ceil(cx + r));
  var minY = Math.max(0, Math.floor(cy - r)), maxY = Math.min(this.h - 1, Math.ceil(cy + r));
  var a = c[3], ia = 1 - a, r2 = r * r, gen = this.gen, rgb = this.rgb, mark = this.mark;
  for (var y = minY; y <= maxY; y++) {
    for (var x = minX; x <= maxX; x++) {
      var dx = x + 0.5 - cx, dy = y + 0.5 - cy;
      if (dx * dx + dy * dy > r2) continue;
      var i = y * this.w + x;
      if (mark[i] === gen) continue;
      mark[i] = gen;
      var j = i * 3;
      rgb[j] = rgb[j] * ia + c[0] * a; rgb[j + 1] = rgb[j + 1] * ia + c[1] * a; rgb[j + 2] = rgb[j + 2] * ia + c[2] * a;
    }
  }
};

// An outline of width w centred on the triangle's edges, with round joins.
Surface.prototype.outline = function (p, w, c) {
  var h = w / 2;
  for (var k = 0; k < 3; k++) {
    var ax = p[k * 2], ay = p[k * 2 + 1], bx = p[((k + 1) % 3) * 2], by = p[((k + 1) % 3) * 2 + 1];
    var dx = bx - ax, dy = by - ay, len = Math.hypot(dx, dy);
    if (len > 1e-6) {
      var nx = (-dy / len) * h, ny = (dx / len) * h;
      this.tri(ax + nx, ay + ny, bx + nx, by + ny, bx - nx, by - ny, c);
      this.tri(ax + nx, ay + ny, bx - nx, by - ny, ax - nx, ay - ny, c);
    }
    this.disk(ax, ay, h, c);
  }
};

function renderFrame(frame, width, height, ss, surface) {
  ss = ss || 3;
  var W = width * ss, H = height * ss;
  var s = surface && surface.w === W && surface.h === H ? surface : new Surface(W, H);
  s.clear(frame.background);
  for (var i = 0; i < frame.tris.length; i++) {
    var t = frame.tris[i], p = t.p.map(function (v) { return v * ss; });
    if (t.fill[3] > 0) { s.gen++; s.tri(p[0], p[1], p[2], p[3], p[4], p[5], t.fill); }
    if (t.stroke[3] > 0 && t.sw > 0.05) { s.gen++; s.outline(p, t.sw * ss, t.stroke); }
  }
  var out = new Uint8ClampedArray(width * height * 4), n = ss * ss;
  for (var y = 0; y < height; y++) {
    for (var x = 0; x < width; x++) {
      var r = 0, g = 0, b = 0;
      for (var sy = 0; sy < ss; sy++) {
        var row = (y * ss + sy) * W + x * ss;
        for (var sx = 0; sx < ss; sx++) { var j = (row + sx) * 3; r += s.rgb[j]; g += s.rgb[j + 1]; b += s.rgb[j + 2]; }
      }
      var o = (y * width + x) * 4;
      out[o] = r / n; out[o + 1] = g / n; out[o + 2] = b / n; out[o + 3] = 255;
    }
  }
  return { pixels: out, surface: s };
}

module.exports = { renderFrame: renderFrame };
