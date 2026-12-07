// The Mockups plugin's render frame (wiki: Mockups plugin › The fence): the module the shell's frame
// loader imports in its own sandboxed realm (crates/papote-app/src/frame_protocol.rs), which can
// make no request and sees nothing of Papote. It exports `draw`, called once per fenced block with
// the block's language, its text and the app's colours, and answers what the shell reads
// (shell/src/ui/lib/diagrams/frameAnswer.ts), which it cleans or checks before it meets the page.
//
// - `mockup-ui`: the tree of components, read and checked here (`parseUi`), answered as
//   `{ papoteUi: 1, width, root }`: the shell draws it with the real components, so this plugin
//   holds no copy of any of them in HTML.
// - `mockup-wireframe`: handed over, as it is, to the plugin of the workspace that draws `salt`
//   (`{ papoteFence: 1, lang: "salt", source }`): no other plugin's code is bundled here.
// - `mockup-html`: the page laid out here and copied as a picture, SVG text (picture.ts).
// - `mockup`: one of the three, told from the text (shared/format.ts).

import { AUTO_LANG, MAX_SOURCE, detectKind, htmlSize, kindOfLang, parseUi, type Kind } from "../shared/format.ts";
import { htmlPicture } from "./picture.ts";
import { themeOf, type Theme } from "./theme.ts";

export interface DrawArgs {
  lang: string;
  source: string;
  theme?: Record<string, unknown>;
}

/** The language the wireframes are handed to: the Diagrams plugin's Salt blocks. */
export const WIREFRAME_LANG = "salt";

async function drawKind(kind: Kind, source: string, theme: Theme): Promise<string> {
  switch (kind) {
    case "wireframe":
      return JSON.stringify({ papoteFence: 1, lang: WIREFRAME_LANG, source });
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
