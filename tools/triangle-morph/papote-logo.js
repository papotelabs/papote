/* <papote-logo>: the Papote mark as a canvas — a square speech box whose triangles fly into a rooster.
 * Needs morph.js loaded first. Sized by CSS (64 px square by default); transparent background.
 *
 *   <papote-logo mode="loop"></papote-logo>      box → rooster → box, forever
 *   <papote-logo mode="once"></papote-logo>      box → rooster once, then stays; a click replays
 *   <papote-logo mode="hover"></papote-logo>     the box at rest; it turns into the rooster while hovered
 *   <papote-logo mode="still"></papote-logo>     the rooster, not animated
 *
 * at="2.5" freezes the mark at that second (for stills and checks).
 * Attributes: box (the speech box's fills, e.g. "cream,#FFE3D6" on a tangerine tile), triangles (120), pattern (auto, or a name / "rain,vortex"), motion (rigid), seed (11).
 * CSS: --logo-gap is the colour of the gaps between triangles: set it to the background behind the logo.
 * With prefers-reduced-motion, every mode shows the still rooster.
 */
(function () {
  'use strict';
  if (typeof TriMorph === 'undefined') throw new Error('papote-logo.js needs morph.js loaded first');

  // The rooster's head, traced as 15 pieces (examples/rooster.json), drawn in this order.
  var ROOSTER = [
    ['#7B2D1F', '290,215 330,250 360,300 400,370 440,450 452,540 452,620 185,620 188,550 225,512 248,460 255,430 285,420 310,380 322,330 320,260'],
    ['#5A1F15', '360,300 400,370 440,450 452,540 452,620 420,620 410,520 380,430 345,340'],
    ['#E8D9C6', '330,330 352,405 326,385'], ['#E8D9C6', '372,400 398,472 366,452'], ['#E8D9C6', '300,470 322,560 290,530'],
    ['#E8D9C6', '396,520 430,600 394,582'], ['#E8D9C6', '236,556 266,612 232,602'],
    ['#D9233A', '180,290 205,225 250,205 290,215 320,260 322,330 300,350 262,400 248,450 215,380 185,330'],
    ['#F2D6D8', '286,296 312,290 323,330 311,380 286,420 256,430 252,372 272,322'],
    ['#E3243B', '100,305 68,250 62,205 80,150 115,170 140,92 160,140 195,70 212,115 295,42 272,95 355,80 397,120 375,140 300,200 250,205 205,225 180,290 130,305'],
    ['#C81E33', '100,345 160,328 157,482 126,470 108,420'],
    ['#E02A3F', '160,325 240,345 248,460 222,512 176,518 155,482'],
    ['#E2B65A', '95,335 135,302 183,310 170,326 130,332'],
    ['#E8742A', '263,272 257,286 243,292 229,286 223,272 229,258 243,252 257,258', 'none'],
    ['#1A1010', '254,272 250,280 241,280 236,272 241,264 250,264', 'none'],
  ];

  var UNIT = 400; // the morph is computed in a 400 × 400 box and scaled to the element
  var reduced = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : { matches: false };

  class PapoteLogo extends HTMLElement {}
  PapoteLogo.observedAttributes = ['at', 'box', 'mode', 'triangles', 'pattern', 'motion', 'seed'];

  PapoteLogo.prototype.connectedCallback = function () {
    var self = this;
    if (!this.shadowRoot) {
      var root = this.attachShadow({ mode: 'open' });
      root.innerHTML = '<style>:host{display:inline-block;width:64px;height:64px;vertical-align:middle}' +
        'canvas{display:block;width:100%;height:100%}</style><canvas part="canvas"></canvas>';
      this.canvas = root.querySelector('canvas');
      this.addEventListener('pointerenter', function () { self.hovered = true; self.wake(); });
      this.addEventListener('pointerleave', function () { self.hovered = false; self.wake(); });
      this.addEventListener('click', function () { if (self.mode() === 'once') { self.t = 0; self.wake(); } });
    }
    if (!this.getAttribute('role')) this.setAttribute('role', 'img');
    if (!this.getAttribute('aria-label')) this.setAttribute('aria-label', 'Papote');
    this.t = 0; this.last = null; this.px = 0;
    this.ro = new ResizeObserver(function () { self.build(); });
    this.ro.observe(this);
    this.onMotion = function () { self.build(); };
    if (reduced.addEventListener) reduced.addEventListener('change', this.onMotion);
  };

  PapoteLogo.prototype.disconnectedCallback = function () {
    if (this.ro) this.ro.disconnect();
    if (reduced.removeEventListener) reduced.removeEventListener('change', this.onMotion);
    cancelAnimationFrame(this.raf); this.raf = 0;
  };

  PapoteLogo.prototype.attributeChangedCallback = function () { if (this.isConnected && this.px) this.build(); };

  PapoteLogo.prototype.mode = function () {
    return reduced.matches ? 'still' : (this.getAttribute('mode') || 'loop');
  };

  // (Re)compute the morph for the element's size: outlines stay about 1 px wide whatever the size.
  PapoteLogo.prototype.build = function () {
    var size = Math.min(this.clientWidth, this.clientHeight);
    if (!size) return;
    var dpr = window.devicePixelRatio || 1;
    this.px = size; this.dpr = dpr;
    this.canvas.width = Math.round(size * dpr); this.canvas.height = Math.round(size * dpr);
    var gap = getComputedStyle(this).getPropertyValue('--logo-gap').trim() || 'cream';
    var sw = Math.min(3, (UNIT / size) * (size < 48 ? 0.6 : 1.1));
    var mode = this.mode();
    var cfg = {
      from: { shape: 'speech-box', fill: this.getAttribute('box') || ['tangerine', 'tangerine2', '#FF8A5C'], stroke: gap, strokeWidth: sw },
      to: { polygons: ROOSTER.map(function (r) { return { fill: r[0], points: r[1], stroke: r[2] }; }), stroke: gap, strokeWidth: sw },
      triangles: +this.getAttribute('triangles') || 120,
      pattern: this.getAttribute('pattern') || 'auto',
      motion: this.getAttribute('motion') || 'rigid',
      seed: +this.getAttribute('seed') || 11,
      width: UNIT, height: UNIT, margin: 0.04, background: 'transparent',
      duration: 2.6, holdStart: 1, holdEnd: 1.8, wobble: size < 48 ? 0 : 0.004,
    };
    if (mode !== 'loop') { cfg.loop = 'once'; cfg.holdStart = 0; cfg.holdEnd = 0; }
    this.morph = TriMorph.createMorph(cfg);
    this.end = mode === 'loop' ? cfg.holdStart + cfg.duration : cfg.duration; // when the rooster is whole
    if (mode === 'still') this.t = this.end;
    this.drawn = null;
    this.wake();
  };

  PapoteLogo.prototype.wake = function () {
    var self = this;
    if (!this.raf && this.morph) this.raf = requestAnimationFrame(function (now) { self.tick(now); });
  };

  PapoteLogo.prototype.tick = function (now) {
    var self = this, m = this.morph, mode = this.mode(), dt = this.last == null ? 0 : Math.min(0.1, (now - this.last) / 1000);
    this.raf = 0;
    var moving = true;
    if (mode === 'loop') this.t += dt;
    else if (mode === 'once') { this.t = Math.min(this.end, this.t + dt); moving = this.t < this.end; }
    else if (mode === 'hover') {
      this.t = Math.max(0, Math.min(this.end, this.t + (this.hovered ? dt : -dt * 1.4)));
      moving = this.hovered ? this.t < this.end : this.t > 0;
    } else { this.t = this.end; moving = false; }
    if (this.hasAttribute('at')) { this.t = +this.getAttribute('at') || 0; moving = false; }
    if (this.drawn !== this.t) {
      var ctx = this.canvas.getContext('2d'), k = (this.px * this.dpr) / UNIT;
      ctx.setTransform(k, 0, 0, k, 0, 0);
      TriMorph.drawFrame(ctx, m.frameAt(this.t), UNIT, UNIT);
      this.drawn = this.t;
    }
    // Keep animating while something moves (the resting breath counts in loop mode only).
    if (moving) { this.last = now; this.raf = requestAnimationFrame(function (n) { self.tick(n); }); }
    else this.last = null;
  };

  // A new seed: with pattern="auto", another pick of patterns.
  PapoteLogo.prototype.reshuffle = function () {
    this.setAttribute('seed', String(1 + Math.floor(Math.random() * 99999)));
  };

  if (!customElements.get('papote-logo')) customElements.define('papote-logo', PapoteLogo);
})();
