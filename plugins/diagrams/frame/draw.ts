// The Diagrams plugin's render frame (wiki: Diagrams plugin): the module the shell's frame loader
// imports in its own sandboxed realm (crates/papote-app/src/frame_protocol.rs), where Tauri's
// frozen `Object.prototype` does not reach, so Mermaid draws. It exports `draw`, called once per
// fenced block with the block's language, its text and the app's colours, and answers SVG text,
// which the shell cleans before it meets the page.
//
// - `mermaid`: Mermaid, bundled whole into this one file, `securityLevel: 'strict'` (labels
//   sanitised, no click handlers), `suppressErrorRendering` (a failure throws its message), in the
//   theme's colours through Mermaid's `base` theme. One render at a time.
// - `salt`: the wireframe parser (salt.ts) and its SVG drawing (saltSvg.ts).

import mermaid from "mermaid";
import { parseSalt } from "./salt.ts";
import { saltSvg } from "./saltSvg.ts";
import { themeOf, type Theme } from "./theme.ts";

export interface DrawArgs {
  lang: string;
  source: string;
  theme?: Record<string, unknown>;
}

let renders = 0;
let queue: Promise<unknown> = Promise.resolve();

function drawMermaid(source: string, t: Theme): Promise<string> {
  const run = async () => {
    mermaid.initialize({
      startOnLoad: false,
      securityLevel: "strict",
      suppressErrorRendering: true,
      theme: "base",
      darkMode: t.dark,
      fontFamily: t.font,
      themeVariables: {
        darkMode: t.dark, fontFamily: t.font, fontSize: "13px", background: t.surface,
        primaryColor: t.accentSoft, primaryBorderColor: t.accent, primaryTextColor: t.text,
        secondaryColor: t.surface2, secondaryBorderColor: t.border, secondaryTextColor: t.text,
        tertiaryColor: t.surface, tertiaryBorderColor: t.border, tertiaryTextColor: t.text,
        lineColor: t.accent, textColor: t.text, mainBkg: t.accentSoft, nodeBorder: t.accent,
        clusterBkg: t.surface2, clusterBorder: t.border, edgeLabelBackground: t.surface,
        noteBkgColor: t.surface2, noteBorderColor: t.border, noteTextColor: t.muted,
      },
    });
    renders += 1;
    const { svg } = await mermaid.render(`diagrams-${String(renders)}`, source);
    return svg;
  };
  const next = queue.then(run, run);
  queue = next.catch(() => undefined);
  return next;
}

export async function draw(args: DrawArgs): Promise<string> {
  const theme = themeOf(args.theme);
  switch (args.lang) {
    case "mermaid":
      return drawMermaid(args.source, theme);
    case "salt": {
      const parsed = parseSalt(args.source);
      if (!parsed.ok) throw new Error(parsed.message);
      return saltSvg(parsed.root, theme);
    }
    default:
      throw new Error(`The Diagrams plugin does not draw ${args.lang} blocks.`);
  }
}
