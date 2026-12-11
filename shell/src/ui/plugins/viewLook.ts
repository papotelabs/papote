// A plugin view's failure, in its slot (RemoteView) or as a tab's page (PluginTabPage), as Tailwind
// class lists (src/styles/tailwind.css): what plugins.css drew. A card's text fallback inside it
// (PluginCardView's `plugin-card-fallback`) takes its own line, in the text colour.

import { cx } from "../lib/native";

const FAILED = "flex flex-wrap rounded-sm text-bad-text [&>*]:flex-[0_1_auto] [&_.plugin-card-fallback]:basis-full [&_.plugin-card-fallback]:text-text";
const FRAMED = "gap-2 border border-bad-border bg-bad-bg p-3 text-sm";

/** In a slot: the line, its Reload, the fallback. */
export const VIEW_FAILED = cx(FAILED, FRAMED, "items-center");
/** A tab's whole page: stacked, at most 40rem wide. */
export const VIEW_FAILED_PAGE = cx(FAILED, FRAMED, "max-inline-[40rem] flex-col items-start");
/**
 * A plugin's tab page (`shell.tab`): a column that scrolls. A view sized by its content (text,
 * forms) takes the page's whole width, inside its padding, and the page scrolls. A view that holds a widget
 * sized by its container (`fills`: a splitter, the code editor, a list or tree, a Markdown
 * document) takes the page's whole width and height instead: each stack on the way to such a
 * widget grows and may shrink, and the widget takes the room left (the editor down to its 12rem,
 * a list to 4.5rem, `--list-min`; a Markdown document scrolls alone), so it follows the window as
 * it resizes. A splitter's regions are columns for the same reason (Splitter.tsx). Such a view
 * runs edge to edge, as an IDE's editor area: the page has no padding around it, and a Markdown
 * document pads its text inside the box that scrolls, so its scrollbar is at the pane's edge. A
 * content-only view keeps the page's padding, unless it opens with its `ui-page-header`
 * (`headed`, tailwind.css: Dice, the Wiki's listing, Claude): that header is then edge to edge
 * as on every tab, and the body under it pads itself. A `ui-scroll` does not make a page fill (a
 * content view may hold a short one); in a page that fills it grows into the room left, uncapped.
 */
export const TAB_PAGE = cx(
  "flex min-block-0 flex-1 flex-col overflow-auto p-5 fills:p-0 headed:p-0",
  "[&>.remote-view]:fills:flex [&>.remote-view]:fills:min-block-0 [&>.remote-view]:fills:flex-[1_1_0] [&>.remote-view]:fills:flex-col",
  "[&>.remote-view>.remote-root]:fills:flex [&>.remote-view>.remote-root]:fills:min-block-0 [&>.remote-view>.remote-root]:fills:flex-[1_1_0] [&>.remote-view>.remote-root]:fills:flex-col",
  "[&_.ui-stack]:fills:min-block-0 [&_.ui-stack]:fills:flex-[1_1_auto]",
  "[&_.ui-scroll]:fills:flex-[1_1_auto] [&_.ui-scroll]:fills:[--scroll-max:none]",
  "[&_.ui-splitter]:flex-[1_1_auto] [&_.ui-code-editor]:flex-[1_1_auto] [&_.ui-diff]:flex-[1_1_auto] [&_.ui-log]:flex-[1_1_auto] [&_.ui-terminal]:flex-[1_1_auto] [&_.ui-markdown]:flex-[1_1_auto] [&_.ui-markdown]:px-5 [&_.ui-markdown]:pbs-4 [&_.ui-virtual-list]:[--list-min:4.5rem]",
);

/** In a status item or a header tab: no frame, the parent's text size, a small Reload. */
export const VIEW_FAILED_COMPACT = cx(
  FAILED,
  "items-center gap-[0.3rem] border-0 bg-transparent px-[0.3rem] py-0 [&_.ui-button]:px-[0.4rem] [&_.ui-button]:py-0",
);
