# Triangle morph

A set of free triangles that goes from a base shape to a target shape. Each point of each triangle moves on its own (its own delay, curve, speed and easing), so the triangles have no fixed form. Fills and outlines change colour on the way. No dependencies.

- **`index.html`**: open it in a browser (works from `file://`). It plays the morph on a canvas with every parameter as a control, exports a GIF and downloads the configuration as JSON. `index.html#t=2&from=circle&to=star&triangles=60` opens paused at 2 s with those settings.
- **`cli.js`**: renders the same morph to an animated GIF.

```sh
node tools/triangle-morph/cli.js --from bubble --to tangram-bird --triangles 40 --out bird.gif
node tools/triangle-morph/cli.js --config morph.json --size 256 --out logo.gif   # a config saved from the page
node tools/triangle-morph/cli.js --help                                          # every option and its default
```

## Shapes

A shape is one of:

- a built-in: `speech-box` (square, tail at the bottom left), `bubble`, `circle`, `square`, `triangle`, `diamond`, `hexagon`, `star`, `heart`, `tangram-bird`, `tangram-square` (the 'Papote logo' mockup's sketch 3), `scatter` (triangles strewn at random) or `point` (all collapsed at the centre);
- an SVG path: `"M10 0 L20 20 L0 20 Z"` (M, L, H, V, C, Q, Z);
- SVG markup, or on the command line a `.svg` or `.html` file, `file#id` taking one `<symbol>` or `<g>`: `--from "../../.papote/design/papote-logo/ideas.html#i-tangram"`;
- a JSON object: `{ "shape": "star", "fill": ["tangerine", "plum2"], "stroke": "cream", "strokeWidth": 2, "scale": 0.8, "rotate": 15, "x": 0, "y": 0 }`, or `{ "polygons": [[[0,0],[10,0],[5,8]], { "points": "0,0 4,0 2,3", "fill": "acc" }] }`.

A polygon marked `"whole": true` is never split further, and its triangles travel together as one piece (the bubble "o"'s tail). Polygons are drawn in the order given: list a piece first to put it behind the others.

Each shape is fitted to the canvas, then triangulated and split until it has the number of triangles asked (more if it needs more; the CLI warns). `fill` is a colour or a list the triangles pick from (`colorPick`: random, cycle, gradient); without it, a polygon keeps its own fill. Colours are `#hex`, `rgb()` or a name of the logo palette: `tangerine`/`acc`, `tangerine2`/`acc2`, `plum`/`ink`, `plum2`/`ink2`, `lilac`, `cream`/`bg`, `night`.

## Parameters

| Key | Default | What it does |
| --- | --- | --- |
| `triangles` | 40 | How many triangles (a slider and a number box in the page) |
| `shapes` | – | Instead of `from`/`to`: several shapes visited in turn (`--shapes "circle|star|heart"`) |
| `pattern` | auto | How each leg moves, see below |
| `motion`, `rigidity` | rigid, 0.7 | How a triangle's points travel, see below |
| `duration`, `holdStart`, `holdEnd` | 2.4, 0.8, 1.2 | Seconds of the morph and of the rests on each shape |
| `loop` | pingpong | `pingpong` (there and back by the same shapes), `loop` (round, back to the first), `once` |
| `fps` | 25 | Frames per second of the GIF (50 at most: players slow shorter frames) |
| `stagger`, `staggerMode` | 0.45, radial | How spread out the starts are, and in what order (random, radial, radial-in, x, y, angle, index) |
| `independence` | 0.6 | 0: a triangle's points leave together; 1: each point keeps its own time |
| `speedJitter` | 0.3 | How much the points' speeds differ |
| `easing` | mixed | `inOutSine`, `inOutCubic`, `outBack`, `outElastic`, `outBounce`… or a random one per point |
| `wander`, `scatter`, `swirl`, `flutter` | 0.35, 0.25, 0, 0.04 | Curve off the straight line, fly outwards mid-way, whole turns around the centre, shiver while moving |
| `wobble`, `wobbleSpeed` | 0.006, 0.6 | A slow breath at rest (seamless over the loop) |
| `match`, `vertexMatch` | nearest, rotate | Which triangle goes where (nearest, farthest, mirror, flip, turn, angle, sorted-x, sorted-y, radius, inside-out, random, index); which corner goes to which (`rotate` never turns a triangle inside out) |
| `vortex`, `lift` | 0, 0 | Curve around the centre; rise (or dip) mid-way |
| `spin` | 0 | With the rigid motions: whole turns each triangle makes on itself |
| `hueSpin`, `via`, `strokeVia`, `colorSpace` | 0, –, –, oklab | Hue turn mid-way; colours fills and outlines pass through; mixing space |
| `background`, `backgroundTo` | cream, – | The background, and the one it fades to |
| `width`, `height`, `margin`, `seed` | 400, 400, 0.12, 7 | Output size, border, and the seed every random choice comes from |

## Motion: how a triangle travels

| `motion` | What it does |
| --- | --- |
| `rigid` (default) | The triangle moves as a whole: its centre follows the pattern's path while it turns and reshapes evenly into its target. It never flips over or tears. |
| `rigid-late` | The same, but it keeps its shape on the way (it only turns and grows or shrinks) and takes the target's shape on arrival. |
| `blend` | Between rigid and free: `rigidity` 1 is rigid, 0 is free. |
| `free` | Each point on its own path and timing: livelier, but triangles stretch, tear and turn over. |

The rigid motions split the map from a triangle onto its target into a turn and a stretch (a polar decomposition, as in as-rigid-as-possible morphing) and interpolate those, rather than the points. They pair the corners in the same turning order, choosing the pairing that asks for the least reshaping. Over all the patterns on the rooster example, `free` has 8% of the triangles turned over in a frame and `blend` 1.4%; the rigid motions have none.

## Patterns

The animation is made of legs, one per move from a shape to the next: with `pingpong` and two shapes, the way there and the way back. Each leg has a pattern, which sets the motion keys (`match`, `vertexMatch`, `stagger`, `staggerMode`, `independence`, `speedJitter`, `easing`, `wander`, `scatter`, `vortex`, `lift`, `swirl`, `flutter`):

| Pattern | What it looks like |
| --- | --- |
| `drift` | Each piece to its nearest place, outer ones last, loose curves |
| `explode` | Bursts outwards, then falls into place |
| `implode` | Sucked through the middle; pieces land on the opposite side |
| `vortex` | Paired by angle, spinning one turn around the centre |
| `swap` | Left and right trade places, arcing over the top |
| `inside-out` | The centre goes to the rim and the rim to the centre |
| `shuffle` | Every piece to a random place, every point on its own |
| `rain` | Thrown up, then falling and bouncing in, bottom row first |
| `wave` | A wave rolling left to right |
| `cross` | Each piece to the farthest place: everything crosses over |
| `tumble` | Pieces flip over, points stretching apart |
| `zip` | One after the other, top to bottom |

`pattern` is `auto` (the default: the seed picks one per leg, never the same twice in a row), a name, a list (`["rain", "vortex"]`, or `--pattern rain,vortex`: one per leg), or `custom` (the motion keys alone). A motion key given in the config wins over the pattern's. In the page, *There* and *Back* pick the legs' patterns, the motion sliders show the chosen one's values (moving one switches to *custom*), and **New pick** draws a new seed.

## Examples

`examples/rooster.json` is a rooster's head traced as 15 pieces; `examples/speech-to-rooster.json` morphs the square speech box into it, raining there and spinning back:

```sh
node tools/triangle-morph/cli.js --config tools/triangle-morph/examples/speech-to-rooster.json --out speech-to-rooster.gif
```

`examples/tangram-square.json` (sketch 3's seven pieces) and `examples/bubble-o.json` (Proposition 1's bubble "o" in 33 triangles: the ring as 12 sectors, since shapes cannot have holes, and the curved tail as one whole piece behind it) make `examples/tangram-to-o.json`.

In the page, choose *custom* for *To* and paste the content of a shape file.

When pieces overlap (an eye on a face), later pieces are drawn on top; during a morph each triangle moves from its place in the base's drawing order to its place in the target's.

## The logo

- `papote-logo.js` is a `<papote-logo>` canvas element (modes loop, once, hover, still; `--logo-gap` sets the gap colour); `logo.html` shows it in use.
- `svg.js` turns a morph into an animated SVG without script (SMIL `<animate>`, sampled and thinned), or a still one.
- `mockup.js` fills the 'Papote logo' mockup's *Animated mark* page with those SVGs as `<symbol>`s, between its `triangle-morph` markers (mockups run no script): `node tools/triangle-morph/mockup.js .papote/design/papote-logo/animated.html` (the rooster), or `… animated-o.html --preset o` (tangram → bubble "o"). Keep the page under the Mockups tab's 512 KB: lower `sampleFps` or the triangle counts in `mockup.js` if it grows.

## Bending mesh

`mesh-morph.js` morphs the tangram square into the bubble "o" as **one mesh** (73 triangles) that bends, rather than loose triangles: both shapes are poses of the same triangles (16 rays × 3 rings around the ring's centre, plus the tail), every point slides along its own ray, so triangles stay joined and never flip, and the hole opens from the centre. A wave (each point leaves a little after the one to its left), one ease-in-out, 1.5 s each way, colours mixed in OKLCH. The mockup's *Tangram → o* page uses it (`mockup.js --preset o`); `node tools/triangle-morph/mesh-morph.js out.gif 300` makes a GIF. It is made for that pair of shapes (star-shaped around one centre); `examples/tangram-to-o.json` is the older loose-triangle version.

## Files

`morph.js` is the engine (no DOM: `createMorph(config).frameAt(seconds)` gives a frame's triangles in pixels; `drawFrame` and `play` draw it on a canvas). `gif.js` encodes GIFs (a palette per frame). `raster.js` draws frames without a canvas, for the CLI.
