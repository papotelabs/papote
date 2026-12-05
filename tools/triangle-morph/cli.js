#!/usr/bin/env node
/* Render a triangle morph to an animated GIF.
 *
 *   node tools/triangle-morph/cli.js --from bubble --to tangram-bird --triangles 40 --out bird.gif
 *   node tools/triangle-morph/cli.js --config my-morph.json --out my.gif --size 256
 *   node tools/triangle-morph/cli.js --list
 *
 * Any key of the config (see README.md or --help) is a flag: --hue-spin 90, --loop once.
 * A shape is a built-in name, an SVG path ("M0 0 L10 0 L5 8 Z"), a .json shape file, or a .svg file
 * (file.svg#symbol-id to take one symbol; an .html file with inline SVG works the same way). --from-fill, --from-stroke, --from-stroke-width and the
 * --to-… ones recolour a shape: --to-fill "tangerine,plum".
 * --pattern picks how each leg moves: auto (the default: one per leg, from the seed), a name, or
 * "explode,vortex" (there, back). --shapes "circle|star|heart" visits several shapes in turn.
 */
'use strict';
var fs = require('fs');
var path = require('path');
var TriMorph = require('./morph.js');
var TriGif = require('./gif.js');
var raster = require('./raster.js');

function camel(s) { return s.replace(/-([a-z])/g, function (_, c) { return c.toUpperCase(); }); }
function value(v) {
  if (v === 'true') return true;
  if (v === 'false') return false;
  if (v === 'null') return null;
  if (/^-?\d+(\.\d+)?$/.test(v)) return parseFloat(v);
  return v;
}

function parseArgs(argv) {
  var out = {};
  for (var i = 0; i < argv.length; i++) {
    var a = argv[i];
    if (!a.startsWith('--')) throw new Error('Unexpected argument: ' + a);
    var eq = a.indexOf('='), k, v;
    if (eq > 0) { k = a.slice(2, eq); v = a.slice(eq + 1); }
    else { k = a.slice(2); v = i + 1 < argv.length && !argv[i + 1].startsWith('--') ? argv[++i] : 'true'; }
    out[camel(k)] = value(v);
  }
  return out;
}

function loadShape(v, base) {
  if (typeof v !== 'string') return v;
  var file = v.split('#')[0], id = v.split('#')[1];
  var full = path.resolve(base, file);
  if (/\.json$/i.test(file) && fs.existsSync(full)) return JSON.parse(fs.readFileSync(full, 'utf8'));
  if (/\.(svg|html?)$/i.test(file) && fs.existsSync(full)) return { svg: fs.readFileSync(full, 'utf8'), svgId: id };
  return v;
}

function shapeWithOverrides(spec, args, prefix) {
  var extra = {};
  ['fill', 'stroke', 'strokeWidth', 'scale', 'rotate', 'x', 'y', 'colorPick', 'size'].forEach(function (k) {
    var flag = prefix + k[0].toUpperCase() + k.slice(1);
    if (args[flag] !== undefined) { extra[k] = args[flag]; delete args[flag]; }
  });
  if (!Object.keys(extra).length) return spec;
  if (typeof spec === 'string') spec = TriMorph.SHAPES.indexOf(spec) >= 0 ? { shape: spec } : /^\s*[Mm]/.test(spec) ? { path: spec } : { svg: spec };
  return Object.assign({}, spec, extra);
}

function help() {
  var d = TriMorph.DEFAULTS;
  console.log('Usage: node tools/triangle-morph/cli.js [--config file.json] [--key value ...] [--out morph.gif]\n');
  console.log('Shapes: ' + TriMorph.SHAPES.join(', ') + ', an SVG path, a .json or .svg file');
  console.log('Patterns: auto, custom, ' + Object.keys(TriMorph.PATTERNS).join(', ') + ' (a comma list: one per leg)');
  console.log('Who goes where (--match): ' + TriMorph.MATCHES.join(', '));
  console.log('Easings: ' + TriMorph.EASINGS.join(', '));
  console.log('Colours: #hex, rgb(), or ' + Object.keys(TriMorph.PALETTE).join(', ') + '\n');
  console.log('Options and their defaults:');
  Object.keys(d).forEach(function (k) {
    console.log('  --' + k.replace(/[A-Z]/g, function (c) { return '-' + c.toLowerCase(); }) + ' ' + JSON.stringify(d[k]));
  });
  console.log('  --size N           width and height at once');
  console.log('  --supersample 3    samples per pixel side (quality vs speed)');
  console.log('  --from-fill, --from-stroke, --from-stroke-width, --from-scale, --from-rotate, --from-x, --from-y (and --to-…)');
}

function main() {
  var args = parseArgs(process.argv.slice(2));
  if (args.help || args.h) return help();
  if (args.list) { console.log(TriMorph.SHAPES.join('\n')); return; }

  var cfg = {}, base = process.cwd();
  if (args.config) {
    var cfile = path.resolve(args.config);
    cfg = JSON.parse(fs.readFileSync(cfile, 'utf8'));
    base = path.dirname(cfile);
    delete args.config;
  }
  var out = path.resolve(args.out || cfg.out || 'morph.gif');
  var ss = args.supersample || 3;
  delete args.out; delete args.supersample;
  if (args.size) { args.width = args.height = args.size; delete args.size; }
  Object.assign(cfg, args);
  cfg.from = shapeWithOverrides(loadShape(cfg.from || TriMorph.DEFAULTS.from, base), cfg, 'from');
  cfg.to = shapeWithOverrides(loadShape(cfg.to || TriMorph.DEFAULTS.to, base), cfg, 'to');
  if (typeof cfg.shapes === 'string') cfg.shapes = cfg.shapes.split(/s*|s*/);
  if (Array.isArray(cfg.shapes)) cfg.shapes = cfg.shapes.map(function (s) { return loadShape(s, base); });
  delete cfg.out;

  var t0 = Date.now();
  var morph = TriMorph.createMorph(cfg);
  morph.warnings.forEach(function (w) { console.warn('warning: ' + w); });
  var gif = new TriGif.GifWriter(morph.width, morph.height, { loop: morph.config.loop === 'once' ? -1 : 0 });
  var surface = null;
  for (var i = 0; i < morph.frameCount; i++) {
    var r = raster.renderFrame(morph.frame(i), morph.width, morph.height, ss, surface);
    surface = r.surface;
    gif.addFrame(r.pixels, TriGif.frameDelay(i, morph.fps));
    if (process.stdout.isTTY) process.stdout.write('\rframe ' + (i + 1) + '/' + morph.frameCount);
  }
  if (process.stdout.isTTY) process.stdout.write('\n');
  var bytes = gif.finish();
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, bytes);
  console.log(out + ': ' + morph.width + '×' + morph.height + ', ' + morph.count + ' triangles, ' + morph.frameCount +
    ' frames, ' + morph.duration.toFixed(2) + ' s, patterns: ' + morph.patterns.join(' → ') + ', ' + Math.round(bytes.length / 1024) + ' KB, made in ' +
    ((Date.now() - t0) / 1000).toFixed(1) + ' s');
}

try { main(); } catch (e) { console.error('error: ' + e.message); process.exit(1); }
