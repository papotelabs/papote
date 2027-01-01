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
/** Why it failed, as the plugin's host said it: wrapped inside the box, a long path broken anywhere, so nothing scrolls sideways. */
export const VIEW_FAILED_REASON = "my-[1em] min-inline-0 max-inline-full rounded-sm bg-code-bg px-3 py-2 font-mono text-xs leading-[1.55] whitespace-pre-wrap [overflow-wrap:anywhere] text-code-text";
/**
 * In a plugin tab or pane that fills, the box that scrolls reaches the pane's edges, so its scroll
 * bar sits on the pane's border with no strip beside it: a Markdown document, a `ui-scroll`, a list
 * or tree run out through the inline padding of the stacks around them (`--pad-inline`, set by each
 * stack in ui/lib/layout.tsx, stopped by any other box) and pad their content inside by as much, so
 * the text stays where it was. A Markdown document's own padding is the page's or the pane's to add
 * (`px-[var(--pad-inline)]` at least). A `ui-scroll` does so only in a page that fills: elsewhere it
 * is a capped box among the content. A list's rows sit in its padding (VirtualList's sizer).
 */
export const SCROLL_AT_EDGE = cx(
  "[&_.ui-markdown]:[--pad-inline:inherit] [&_.ui-markdown]:-mx-[var(--pad-inline)]",
  "fills:[&_.ui-scroll]:[--pad-inline:inherit] fills:[&_.ui-scroll]:-mx-[var(--pad-inline)] fills:[&_.ui-scroll]:px-[var(--pad-inline)]",
  "[&_.ui-list]:[--pad-inline:inherit] [&_.ui-list]:-mx-[var(--pad-inline)]",
  "[&_.ui-list>.ui-virtual-list]:[--pad-inline:inherit] [&_.ui-list>.ui-virtual-list]:px-[var(--pad-inline)]",
);

/**
 * In a page that fills, a fold below a Markdown document (the Wiki's Sources): its `ui-scroll` is
 * capped at 12rem rather than 24, and the document keeps 8rem, a few lines, the page scrolling when
 * even that leaves no room (an 800px-high window with the fold open). `fills:` comes first, as it
 * is the page that fills: after the selector, it would ask it of the fold's own box, which does not. A
 * plugin's fold sits in a wrapper (RemoteFeedback.tsx), hence the `~*>`.
 */
export const FOLD = "fills:[&_.ui-disclosure_.ui-scroll]:[--scroll-max:12rem] [&_.ui-markdown:has(~*>.ui-disclosure)]:min-block-[8rem]";

/**
 * A tab page's own scroll box, in the two shapes that make the page fill (`fills`, tailwind.css):
 * straight under the view's root, or straight under a stack of the root. The box grows and shrinks
 * into the room left, uncapped (no 24rem), and the stack that holds it does too, so a header before
 * the box and a footer row after it keep their height and stay in sight. Written from the page: a
 * `ui-scroll` anywhere else (in a lent view, a picture, deeper in this one) is left alone.
 */
const PAGE_SCROLL = cx(
  "[&>.remote-view>.remote-root>.ui-scroll]:flex-[1_1_auto] [&>.remote-view>.remote-root>.ui-scroll]:[--scroll-max:none]",
  "[&>.remote-view>.remote-root>.ui-stack>.ui-scroll]:flex-[1_1_auto] [&>.remote-view>.remote-root>.ui-stack>.ui-scroll]:[--scroll-max:none]",
  "[&>.remote-view>.remote-root>.ui-stack:has(>.ui-scroll)]:min-block-0 [&>.remote-view>.remote-root>.ui-stack:has(>.ui-scroll)]:flex-[1_1_auto]",
);

/**
 * A tab page holding a box with a width of its own (`ui-scroll` with `contentWidth`, SCROLL_WIDE: a
 * live mockup): the page is a column down to that box, through the stacks and the panel that hold
 * it. A box shorter than the room left keeps its content's height; a taller one is cut to that room
 * and scrolls both ways inside, so its sideways bar sits at the page's bottom, in view while the
 * mockup's top is. Its panel keeps at least 17rem, or its content's height when shorter, the page
 * scrolling when even that leaves no room (a small window). What stands before it (the header, a
 * note) keeps its height.
 *
 * That minimum is `calc-size` where the engine has it (Chromium). Elsewhere (WebKit, Firefox) the
 * declaration is dropped, and WIDE_FALLBACK gives the same minimum by the flex item's automatic one,
 * which is the smaller of its content's height and its preferred size: the panel is 17rem by
 * `block-size` but sized by its content (`flex-basis: content`), and clips rather than scrolls, as a
 * scroll container has no automatic minimum. It needs a flex column around the panel, so it is
 * written for a panel under a stack or the view's root only.
 */
const WIDE_PAGE = cx(
  "[&:has(.ui-scroll-wide)>.remote-view]:flex [&:has(.ui-scroll-wide)>.remote-view]:min-block-0 [&:has(.ui-scroll-wide)>.remote-view]:flex-[1_1_0] [&:has(.ui-scroll-wide)>.remote-view]:flex-col",
  "[&:has(.ui-scroll-wide)>.remote-view>.remote-root]:flex [&:has(.ui-scroll-wide)>.remote-view>.remote-root]:min-block-0 [&:has(.ui-scroll-wide)>.remote-view>.remote-root]:flex-[1_1_0] [&:has(.ui-scroll-wide)>.remote-view>.remote-root]:flex-col",
  "[&_.ui-stack:has(.ui-scroll-wide)]:min-block-0 [&_.ui-stack:has(.ui-scroll-wide)]:flex-[0_1_auto]",
  "[&_.ui-panel:has(>.ui-scroll-wide)]:flex-[0_1_auto] [&_.ui-panel:has(>.ui-scroll-wide)]:min-block-[calc-size(max-content,min(size,17rem))]",
  "[&_.ui-scroll-wide]:min-block-0 [&_.ui-scroll-wide]:flex-[0_1_auto]",
);

/**
 * WIDE_PAGE's panel minimum in an engine without `calc-size`: the same, by the flex item's automatic
 * minimum. Written out whole, so Tailwind finds each class.
 */
const WIDE_FALLBACK = cx(
  "not-supports-[min-block-size:calc-size(max-content,size)]:[&_:is(.ui-stack,.remote-root)>.ui-panel:has(>.ui-scroll-wide)]:block-[17rem]",
  "not-supports-[min-block-size:calc-size(max-content,size)]:[&_:is(.ui-stack,.remote-root)>.ui-panel:has(>.ui-scroll-wide)]:basis-[content]",
  "not-supports-[min-block-size:calc-size(max-content,size)]:[&_:is(.ui-stack,.remote-root)>.ui-panel:has(>.ui-scroll-wide)]:min-block-[auto]",
  "not-supports-[min-block-size:calc-size(max-content,size)]:[&_:is(.ui-stack,.remote-root)>.ui-panel:has(>.ui-scroll-wide)]:overflow-clip",
);

/**
 * A tab page whose body is a `ui-frame` with no height (`framed`, tailwind.css): the page drops its
 * padding, the column from the page down to the frame takes the page's height, and only the stacks
 * that hold the frame grow, so a header's region and an empty one beside it keep their own height.
 * The frame takes the room left, down to 12rem, the page scrolling when even that leaves no room. Its
 * `flex-basis` beats the iframe's own `block-size: 100%` (frameElement.ts), which resolves to nothing
 * in a page whose height is not set and left it at an iframe's default 150px. The stacks and the
 * frame are those `framed` names (`frame-column`, `page-frame`): another frame in the same page,
 * deeper or in a grid's cell, keeps its layout.
 */
const FRAME_PAGE = cx(
  "framed:p-0",
  "framed:[&>.remote-view]:flex framed:[&>.remote-view]:min-block-0 framed:[&>.remote-view]:flex-[1_1_0] framed:[&>.remote-view]:flex-col",
  "framed:[&>.remote-view>.remote-root]:flex framed:[&>.remote-view>.remote-root]:min-block-0 framed:[&>.remote-view>.remote-root]:flex-[1_1_0] framed:[&>.remote-view>.remote-root]:flex-col",
  "framed:frame-column:min-block-0 framed:frame-column:flex-[1_1_auto]",
  "framed:page-frame:min-block-[12rem] framed:page-frame:flex-[1_1_0]",
);

/**
 * A headed page whose body is what scrolls (`pinned`, tailwind.css): the column from the page to
 * the header's parent takes the page's height (`page-column`), and the body after the header takes
 * the room left and scrolls (`page-body`), so the header stays still above it and the scroll bar
 * runs from the header's bottom edge to the pane's, at its right edge. The body's `min-block-0`
 * beats TAB_PAGE's `ui-grid-fixed` rule (its selector is the more specific): the grid's own stacks
 * inside keep their height and the body scrolls them. In a page that fills, the widget inside takes
 * the body's room as it took the page's, and the body scrolls only when even its minimum leaves no
 * room. What takes the focus in it is scrolled into the body, below the header, by the browser
 * alone. The column passes no `--pad-inline` on: a body with no padding of its own under a padded
 * stack would else run its Markdown or list out past its own edges, where it clips them.
 */
export const PINNED = cx(
  "pinned:page-column:flex pinned:page-column:min-block-0 pinned:page-column:flex-[1_1_0] pinned:page-column:flex-col pinned:page-column:[--pad-inline:0px]",
  "pinned:page-body:min-block-0 pinned:page-body:flex-[1_1_0] pinned:page-body:overflow-auto",
);

/**
 * A plugin's tab page (`shell.tab`): a column that scrolls. A view sized by its content (text,
 * forms) takes the page's whole width, inside its padding, and the page scrolls. A view that holds a widget
 * sized by its container (`fills`: a splitter, the code editor, a list or tree, a Markdown
 * document) takes the page's whole width and height instead: each stack on the way to such a
 * widget grows and may shrink, and the widget takes the room left (the editor down to its 12rem,
 * a list to 4.5rem, `--list-min`; a Markdown document scrolls alone), so it follows the window as
 * it resizes. A splitter's regions are columns for the same reason (Splitter.tsx). Such a view
 * runs edge to edge, as an IDE's editor area: the page has no padding around it, and the box that
 * scrolls reaches the pane's edges through the stacks' padding (SCROLL_AT_EDGE), a Markdown
 * document padding its text inside it by that and `px-5`, so its scrollbar is at the pane's edge. A
 * content-only view keeps the page's padding, unless it opens with its `ui-page-header`
 * (`headed`, tailwind.css: Dice, the Wiki's listing, Claude): that header is then edge to edge
 * as on every tab, and the body under it pads itself. A view whose page-level body is a `ui-scroll`
 * fills too, in two shapes: the scroll box straight under the view's root, or straight under a
 * stack of the root (a header, the scroll box, a footer row). That box takes the room left,
 * uncapped, and what is beside it keeps its own height, so the footer stays in sight. A `ui-scroll`
 * deeper does not make a page fill (a content view may hold a short one); in a page that fills for
 * another widget, one that holds such a widget grows into the room left, uncapped, and one in a
 * fold is a short box among the content (FOLD). A box with a width of its own (a live mockup) is
 * cut to the room left when taller, so its sideways bar stays in view (WIDE_PAGE). A `ui-frame`
 * with no height at the page's level takes the room left too, edge to edge (FRAME_PAGE).
 *
 * Where the page would scroll under that header (a dashboard, a long content view, a page that
 * fills squeezed in a short window), the body under it scrolls instead, the header staying still
 * above it, so the scroll bar starts at the header's bottom edge (PINNED), in the shapes `pinned`
 * names (tailwind.css): the header and one body in their parent, then only dialogs, through
 * only-child stacks. In any other shape (more than one node after the
 * header), the page scrolls and the header (`page-head`) sticks to its top: on the page's
 * background, above what scrolls under it (a grid's layers go up to 21) and under the overlays
 * (60), and what the keyboard focuses is scrolled clear of it, not under it (the page's scroll
 * padding: a header's one row and a little, 3.5rem). Where the page does not scroll (a view that
 * fills) the header stays where it was. In a page with a stack that `fills` (a Note's Markdown or
 * an empty state in a panel makes a dashboard's stacks so), the stacks shrink to the room they
 * have: a stack that holds a `fixedRows` grid (`ui-grid-fixed`) keeps its content's height there,
 * as such a grid never shrinks, so that page (or its pinned body) scrolls whatever its stacks do;
 * so does a stack that holds a diff, which keeps 12rem.
 */
export const TAB_PAGE = cx(
  "flex min-block-0 flex-1 flex-col overflow-auto p-5 fills:p-0 headed:p-0",
  "page-head:sticky page-head:inset-bs-0 page-head:z-30 page-head:bg-bg headed:[scroll-padding-block-start:3.5rem]",
  PINNED,
  "[&_.ui-stack:has(.ui-grid-fixed)]:fills:min-block-[auto]",
  // A diff that fills keeps 12rem, as the editor does, and the stacks around it its height and theirs:
  // in a short page (a narrow window's Review) the page scrolls, never a diff of one line nor a bar over it.
  "[&_.ui-stack:has(.ui-diff)]:fills:min-block-[auto] fills:[&_.ui-diff]:min-block-[12rem]",
  "fills:[&>.remote-view]:flex fills:[&>.remote-view]:min-block-0 fills:[&>.remote-view]:flex-[1_1_0] fills:[&>.remote-view]:flex-col",
  "fills:[&>.remote-view>.remote-root]:flex fills:[&>.remote-view>.remote-root]:min-block-0 fills:[&>.remote-view>.remote-root]:flex-[1_1_0] fills:[&>.remote-view>.remote-root]:flex-col",
  "[&_.ui-stack]:fills:min-block-0 [&_.ui-stack]:fills:flex-[1_1_auto]",
  "[&_.ui-scroll]:fills:flex-[1_1_auto] [&_.ui-scroll]:fills:[--scroll-max:none]",
  PAGE_SCROLL,
  WIDE_PAGE,
  WIDE_FALLBACK,
  FRAME_PAGE,
  "[&_.ui-splitter]:flex-[1_1_auto] [&_.ui-code-editor]:flex-[1_1_auto] [&_.ui-diff]:flex-[1_1_auto] [&_.ui-log]:flex-[1_1_auto] [&_.ui-terminal]:flex-[1_1_auto] [&_.ui-markdown]:flex-[1_1_auto] [&_.ui-markdown]:pbs-4 [&_.ui-virtual-list]:[--list-min:4.5rem]",
  "[&_.ui-markdown]:px-[calc(var(--pad-inline)_+_var(--space-5))]",
  FOLD,
  SCROLL_AT_EDGE,
);

/** In a status item or a header tab: no frame, the parent's text size, a small Reload. */
export const VIEW_FAILED_COMPACT = cx(
  FAILED,
  "items-center gap-[0.3rem] border-0 bg-transparent px-[0.3rem] py-0 [&_.ui-button]:px-[0.4rem] [&_.ui-button]:py-0",
);
