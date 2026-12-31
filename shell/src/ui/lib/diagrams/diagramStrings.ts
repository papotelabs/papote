// The words of the drawings: the viewer's toolbar, a fenced block's states, the graph's notes and
// the reasons a frame's answer is refused, by key: the shell has no i18n layer yet (wiki: UI
// component guidelines, "How the shell does it"); catalog.ts fills them. Nothing is concatenated
// in a component.

import { catalogue } from "../../../state/catalog";

const EN = {
  "viewer.zoom": "Zoom",
  "viewer.zoomOut": "Zoom out",
  "viewer.zoomIn": "Zoom in",
  "viewer.fit": "Fit",
  "viewer.maximise": "Maximise",
  "viewer.maximised": "Shown maximised.",
  "viewer.actual": "Actual size (100%)",
  "viewer.close": "Close",
  "viewer.loading": "Loading the image…",
  /** A picture of a text, a button that shows it large: `{name}` is its alt text. */
  "viewer.open": "Open {name} larger",
  "viewer.openUnnamed": "Open the image larger",
  /** A fenced block's name when its drawing gives none, by what the block is (`fenceNoun`). */
  "fence.label.diagram": "Diagram",
  "fence.label.wireframe": "Wireframe",
  "fence.label.mockup": "Mockup",
  /** A fenced block shown as code (no frames, no drawer, or not drawn): the name of the box its source scrolls in. */
  "fence.source.diagram": "Diagram source",
  "fence.source.wireframe": "Wireframe source",
  "fence.source.mockup": "Mockup source",
  "fence.busy.diagram": "Drawing the diagram…",
  "fence.busy.wireframe": "Drawing the wireframe…",
  "fence.busy.mockup": "Drawing the mockup…",
  /** Above a block that was not drawn; `{reason}` is the drawer's own words (a syntax error) or one of the three below. */
  "fence.failed.diagram": "This diagram could not be drawn: {reason}",
  "fence.failed.wireframe": "This wireframe could not be drawn: {reason}",
  "fence.failed.mockup": "This mockup could not be drawn: {reason}",
  "fence.notStarted": "the plugin that draws it did not start.",
  "fence.stopped": "the plugin that draws it was stopped or reloaded.",
  "fence.slow": "drawing it took too long.",
  /** What unfolds the source of a block that was not drawn, and what its drawer said, for the plugin's author. */
  "fence.showSource": "Show source",
  "fence.detail": "What the plugin reported: {detail}",
  "fence.handedTwice": "The drawing frame handed the block over to another frame that handed it over again.",
  "fence.noDrawer": "No plugin of this workspace draws {lang} blocks: add the plugin that does.",
  "answer.neither": "The drawing frame answered something that is neither a picture nor a tree.",
  "answer.rootNotComponent": "The picture's root is not a component.",
  "answer.noLang": "The drawing frame handed the block over without a language and a text.",
  "answer.tooMany": "The picture has more than {max} components.",
  "answer.tooDeep": "The picture is nested more than {max} deep.",
  "answer.noTag": "A component of the picture has no tag.",
  "answer.refusedTag": "The picture may not use {tag}.",
  "graph.nodesCut": "Only the first {max} nodes are drawn.",
  "graph.edgesCut": "Only the first {max} arrows are drawn.",
  /** A collapsed group's box: how many nodes it holds. */
  "graph.members.one": "{count} node",
  "graph.members.other": "{count} nodes",
} as const;

export const diagramWords = catalogue<keyof typeof EN>(EN);

/** What a fenced block that a plugin draws is called to the person. */
export type FenceNoun = "diagram" | "wireframe" | "mockup";

/** The noun of a fence language: the Mockups plugin's `mockup-*` are mockups, `salt` a wireframe, any other a diagram. */
export function fenceNoun(lang: string): FenceNoun {
  const name = lang.trim().toLowerCase();
  if (name.startsWith("mockup-")) return "mockup";
  return name === "salt" ? "wireframe" : "diagram";
}
