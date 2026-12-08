// The Mockups plugin's render frame (wiki: Mockups plugin › The fence): the module the shell's frame
// loader imports in its own sandboxed realm (crates/papote-app/src/frame_protocol.rs), which can
// make no request and sees nothing of Papote. It exports `draw`, called once per fenced block with
// the block's language, its text and the app's colours, and answers what the shell reads
// (shell/src/ui/lib/diagrams/frameAnswer.ts), which it cleans or checks before it meets the page.
//
// - `mockup-ui`: the tree of components, read and checked here (`parseUi`), answered as
//   `{ papoteUi: 1, width, root }`: the shell draws it with the real components, so this plugin
//   holds no copy of any of them in HTML.
// - `mockup-wireframe`: drawn here as SVG by the Diagrams plugin's Salt parser and drawing
//   (plugins/diagrams/frame/salt.ts and saltSvg.ts), imported at build time and bundled into this
//   frame, so a wireframe draws in a workspace without the Diagrams plugin (wiki: Mockups plugin ›
//   Three kinds). Those modules are pure: no dependency, no request, no DOM.
// - `mockup-html`: the page laid out here and copied as a picture, SVG text (picture.ts).
// - `mockup`: one of the three, told from the text (shared/format.ts).

import { parseSalt } from "../../diagrams/frame/salt.ts";
import { saltSvg } from "../../diagrams/frame/saltSvg.ts";
import { AUTO_LANG, MAX_SOURCE, detectKind, htmlSize, kindOfLang, parseUi, type Kind } from "../shared/format.ts";
import { htmlPicture } from "./picture.ts";
import { themeOf, type Theme } from "./theme.ts";

export interface DrawArgs {
  lang: string;
  source: string;
  theme?: Record<string, unknown>;
}

/** A wireframe as SVG text, or the parser's reason. */
export function wireframeSvg(source: string, theme: Theme): string {
  const parsed = parseSalt(source);
  if (!parsed.ok) throw new Error(parsed.message);
  return saltSvg(parsed.root, theme);
}

async function drawKind(kind: Kind, source: string, theme: Theme): Promise<string> {
  switch (kind) {
    case "wireframe":
      return wireframeSvg(source, theme);
    case "html": {
      const size = htmlSize(source);
      return htmlPicture(source, { width: size.width, minHeight: size.minHeight, theme });
    }
    case "ui": {
      const parsed = parseUi(source);
      if (!parsed.ok) throw new Error(parsed.message);
      return JSON.stringify({ papoteUi: 1, width: parsed.value.width, root: parsed.value.root });
    }
  }
}

/** Called by the frame's loader for each block, which awaits the answer (as for the Diagrams plugin's frame). */
export async function draw(args: DrawArgs): Promise<string> {
  if (args.source.length > MAX_SOURCE) throw new Error(`The mockup is longer than ${MAX_SOURCE} characters.`);
  const kind = args.lang === AUTO_LANG ? detectKind(args.source) : kindOfLang(args.lang);
  if (kind === null) throw new Error(`The Mockups plugin does not draw ${args.lang} blocks.`);
  return drawKind(kind, args.source, themeOf(args.theme));
}
