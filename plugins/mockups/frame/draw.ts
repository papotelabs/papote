// The Mockups plugin's render frame (wiki: Mockups plugin › The fence): the module the shell's frame
// loader imports in its own sandboxed realm (crates/papote-app/src/frame_protocol.rs), which can
// make no request and sees nothing of Papote. It exports `draw`, called once per fenced block with
// the block's language, its text and the app's colours, and answers SVG text, which the shell
// cleans before it meets the page.
//
// - `mockup-wireframe`: the Diagrams plugin's Salt parser and drawing, bundled in.
// - `mockup-html`: the page laid out here and copied as a picture (picture.ts).
// - `mockup-ui`: the components written as HTML that looks like them (uiHtml.ts), then as html.
// - `mockup`: one of the three, told from the text (shared/format.ts).

import { parseSalt } from "../../diagrams/frame/salt.ts";
import { saltSvg } from "../../diagrams/frame/saltSvg.ts";
import { AUTO_LANG, MAX_SOURCE, detectKind, htmlSize, kindOfLang, parseUi, type Kind } from "../shared/format.ts";
import { htmlPicture } from "./picture.ts";
import { themeOf, type Theme } from "./theme.ts";
import { uiCss, uiHtml } from "./uiHtml.ts";

export interface DrawArgs {
  lang: string;
  source: string;
  theme?: Record<string, unknown>;
}

async function drawKind(kind: Kind, source: string, theme: Theme): Promise<string> {
  switch (kind) {
    case "wireframe": {
      const parsed = parseSalt(source);
      if (!parsed.ok) throw new Error(parsed.message);
      return saltSvg(parsed.root, theme);
    }
    case "html": {
      const size = htmlSize(source);
      return htmlPicture(source, { width: size.width, minHeight: size.minHeight, theme });
    }
    case "ui": {
      const parsed = parseUi(source);
      if (!parsed.ok) throw new Error(parsed.message);
      const body = `<div style="padding:0">${uiHtml(parsed.value.root, theme)}</div>`;
      return htmlPicture(body, { width: parsed.value.width, minHeight: 0, theme, baseCss: uiCss(theme) });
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
