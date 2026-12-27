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
  /** A drawing's name when it gives none. */
  "fence.label": "Diagram",
  /** A fenced block shown as code: its name. */
  "fence.source": "Diagram source",
  "fence.busy": "Drawing the diagram…",
  /** A tree of components drawn as a picture (UiPicture). */
  "fence.picture": "Mockup",
  "fence.failed": "This diagram could not be drawn: {reason}",
  /** A `salt` block: the Mockups plugin's wireframes. */
  "fence.failedWireframe": "This wireframe could not be drawn: {reason}",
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
