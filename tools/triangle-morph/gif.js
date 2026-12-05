/* A small GIF89a encoder: RGBA frames in, an animated GIF out. No dependencies.
 * Each frame gets its own 256-colour palette (the most used colours of the frame), so colours
 * that change from frame to frame stay true.
 *
 *   var gif = new GifWriter(width, height, { loop: 0 });   // loop 0: forever; -1: play once
 *   gif.addFrame(rgba, delayInHundredths);
 *   var bytes = gif.finish();                              // Uint8Array
 */
(function (root, factory) {
  var api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.TriGif = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  function ByteSink() { this.buf = new Uint8Array(1 << 16); this.len = 0; }
  ByteSink.prototype.byte = function (b) {
    if (this.len === this.buf.length) { var nb = new Uint8Array(this.buf.length * 2); nb.set(this.buf); this.buf = nb; }
    this.buf[this.len++] = b & 255;
  };
  ByteSink.prototype.u16 = function (v) { this.byte(v & 255); this.byte((v >> 8) & 255); };
  ByteSink.prototype.str = function (s) { for (var i = 0; i < s.length; i++) this.byte(s.charCodeAt(i)); };
  ByteSink.prototype.bytes = function (a) { for (var i = 0; i < a.length; i++) this.byte(a[i]); };

  // Popularity quantizer on a 15-bit histogram; the rare colours (edges) go to their nearest entry.
  function quantize(rgba) {
    var n = rgba.length >> 2, counts = new Uint32Array(32768);
    var sr = new Float64Array(32768), sg = new Float64Array(32768), sb = new Float64Array(32768);
    var keys = new Uint16Array(n);
    for (var i = 0, j = 0; i < n; i++, j += 4) {
      var k = ((rgba[j] >> 3) << 10) | ((rgba[j + 1] >> 3) << 5) | (rgba[j + 2] >> 3);
      keys[i] = k; counts[k]++; sr[k] += rgba[j]; sg[k] += rgba[j + 1]; sb[k] += rgba[j + 2];
    }
    var used = [];
    for (k = 0; k < 32768; k++) if (counts[k]) used.push(k);
    used.sort(function (a, b) { return counts[b] - counts[a]; });
    var top = used.slice(0, 256), pal = [], lut = new Int16Array(32768).fill(-1);
    top.forEach(function (key, idx) {
      pal.push([Math.round(sr[key] / counts[key]), Math.round(sg[key] / counts[key]), Math.round(sb[key] / counts[key])]);
      lut[key] = idx;
    });
    var index = new Uint8Array(n);
    for (i = 0; i < n; i++) {
      k = keys[i];
      var p = lut[k];
      if (p < 0) {
        var r = sr[k] / counts[k], g = sg[k] / counts[k], b = sb[k] / counts[k], best = 0, bd = Infinity;
        for (var q = 0; q < pal.length; q++) {
          var dr = pal[q][0] - r, dg = pal[q][1] - g, db = pal[q][2] - b, d = 2 * dr * dr + 4 * dg * dg + 3 * db * db;
          if (d < bd) { bd = d; best = q; }
        }
        lut[k] = p = best;
      }
      index[i] = p;
    }
    return { palette: pal, index: index };
  }

  function lzw(sink, index, minCode) {
    var clear = 1 << minCode, eoi = clear + 1, size = minCode + 1, next = eoi + 1;
    var dict = new Map(), cur = 0, bits = 0, block = [];
    function emit(code) {
      cur |= code << bits; bits += size;
      while (bits >= 8) {
        block.push(cur & 255); cur >>>= 8; bits -= 8;
        if (block.length === 255) { sink.byte(255); sink.bytes(block); block = []; }
      }
    }
    sink.byte(minCode);
    emit(clear);
    var prefix = index[0];
    for (var i = 1; i < index.length; i++) {
      var k = index[i], key = (prefix << 8) | k, hit = dict.get(key);
      if (hit !== undefined) { prefix = hit; continue; }
      emit(prefix);
      if (next === 4096) { emit(clear); dict.clear(); size = minCode + 1; next = eoi + 1; }
      else { if (next >= 1 << size) size++; dict.set(key, next++); }
      prefix = k;
    }
    emit(prefix);
    emit(eoi);
    if (bits > 0) block.push(cur & 255);
    if (block.length) { sink.byte(block.length); sink.bytes(block); }
    sink.byte(0);
  }

  function GifWriter(width, height, opts) {
    opts = opts || {};
    this.w = width; this.h = height; this.s = new ByteSink();
    var s = this.s;
    s.str('GIF89a'); s.u16(width); s.u16(height); s.byte(0); s.byte(0); s.byte(0);
    if (opts.loop == null || opts.loop >= 0) {
      s.byte(0x21); s.byte(0xff); s.byte(11); s.str('NETSCAPE2.0'); s.byte(3); s.byte(1); s.u16(opts.loop || 0); s.byte(0);
    }
  }
  GifWriter.prototype.addFrame = function (rgba, delay) {
    var q = quantize(rgba), s = this.s;
    var bitsN = 1;
    while (1 << bitsN < q.palette.length) bitsN++;
    s.byte(0x21); s.byte(0xf9); s.byte(4); s.byte(1 << 2); s.u16(Math.max(0, Math.round(delay))); s.byte(0); s.byte(0);
    s.byte(0x2c); s.u16(0); s.u16(0); s.u16(this.w); s.u16(this.h); s.byte(0x80 | (bitsN - 1));
    for (var i = 0; i < 1 << bitsN; i++) {
      var c = q.palette[i] || [0, 0, 0];
      s.byte(c[0]); s.byte(c[1]); s.byte(c[2]);
    }
    lzw(s, q.index, Math.max(2, bitsN));
  };
  GifWriter.prototype.finish = function () { this.s.byte(0x3b); return this.s.buf.slice(0, this.s.len); };

  // Delays in 1/100 s for frame i at fps, rounded so that they add up to the right total.
  function frameDelay(i, fps) { return Math.round(((i + 1) * 100) / fps) - Math.round((i * 100) / fps); }

  return { GifWriter: GifWriter, frameDelay: frameDelay };
});
