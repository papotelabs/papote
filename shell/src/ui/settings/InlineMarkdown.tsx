// Draws a short text with its inline Markdown (state/inlineMarkdown.ts): code spans, emphasis and
// `https:` links, which open outside Papote through MarkdownTree's own link handling. A text with
// nothing to draw stays its words.

import { Show, createMemo } from "solid-js";
import { inlineMarkdown } from "../../state/inlineMarkdown";
import { MdInlines, type MdDraw } from "../lib/MarkdownTree";
import { MD_CODE } from "./storeLook";

const DRAW: MdDraw = {
  look: {
    p: "",
    heading: { 1: "", 2: "", 3: "", 4: "", 5: "", 6: "" },
    pre: "",
    preCode: "",
    quote: "",
    list: "",
    task: "",
    code: MD_CODE,
    link: "",
    hr: "",
    tableWrap: "",
    table: "",
    th: "",
    td: "",
    picture: "",
  },
  // The store policy loads no image here (no listed `aboutImages`): its words stay.
  image: (_path, alt) => alt,
  // The store policy keeps no local link.
  local: () => undefined,
};

export function InlineMarkdown(props: { text: string }) {
  const nodes = createMemo(() => inlineMarkdown(props.text));
  return (
    <Show when={nodes()} fallback={props.text}>
      {(n) => <MdInlines nodes={n()} draw={DRAW} />}
    </Show>
  );
}
