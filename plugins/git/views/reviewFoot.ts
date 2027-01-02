// The lines under the Review pane's chooser (reviewChooser.ts): what no row matched, the worktrees
// left out with Show them, the branches listed under Branches with Show branches. Each keeps its
// place and its texts, so a change sets them in place and the button stays the node the person
// pressed.

import { el, refill, setText, text, type ElementNode, type MutationRecord, type WireText } from "@papote/plugin/view";

/** A line under the list kept while it shows: its place, and its texts to set. */
export interface FootLine {
  box: ElementNode<"ui-stack">;
  shown: boolean;
  texts: { node: WireText; said: string }[];
  /** What its button does. */
  press: () => void;
}

/** A line of `texts` (its sentence, then its button's label); none while `texts` is null. */
export function footLine(texts: string[] | null, press: () => void): FootLine {
  const line: FootLine = { box: el("ui-stack", { gap: 0 }, []), shown: false, texts: [], press };
  if (texts !== null) {
    line.box = el("ui-stack", { gap: 0 }, [footNode(line, texts)]);
    line.shown = true;
  }
  return line;
}

/** A foot line's node, its texts kept in `line` to be set later. */
function footNode(line: FootLine, texts: string[]): ElementNode {
  line.texts = texts.map((said) => ({ node: text(said), said }));
  const [first, toggle] = line.texts;
  const lead = el("ui-text", { size: "small", emphasis: "low" }, first === undefined ? [] : [first.node]);
  if (toggle === undefined) return lead;
  const button = el("ui-button", { size: "small", emphasis: "low" }, [toggle.node], { press: () => line.press() });
  return el("ui-row", { gap: 1, align: "center", wrap: true }, [lead, button]);
}

/** A foot line shown or gone, or its texts set: its button stays the node the person pressed. */
export function paintFoot(line: FootLine, texts: string[] | null): MutationRecord[] {
  const shown = texts !== null;
  if (shown !== line.shown) {
    const out = refill(line.box, line.shown ? 1 : 0, texts === null ? [] : [footNode(line, texts)]);
    line.shown = shown;
    return out;
  }
  if (texts === null) return [];
  return line.texts.flatMap((t, i) => {
    const said = texts[i] ?? "";
    if (said === t.said) return [];
    t.said = said;
    return [setText(t.node, said)];
  });
}
