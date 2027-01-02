// The link look every screen shares (mockup: ui-lib/links, option B "Clean titles"), every class
// written whole. A link among words is in its text's own colour, over a thin soft underline (the
// `--link-line` token) that turns to the text's colour on hover and keyboard focus. A link that is a
// row's title or cell (a select list's row, a table's row: ROW_LINKS) is drawn heavier with no
// underline until the row or the link is hovered, or the link has keyboard focus. base.css's
// `:any-link` gives a bare `<a>` the same words look.

import { cx } from "./native";

/** The underline's shape: 1px, 3px under the text. Its colour is LINK_SOFT_LINE's, or the text's. */
export const LINK_UNDERLINE = "underline decoration-1 underline-offset-3";
/** The underline's colour: the soft line at rest, the text's own on hover and on keyboard focus. */
export const LINK_SOFT_LINE = "decoration-link-line hover:decoration-current focus-visible:decoration-current";
/**
 * A link among words, in the text's own colour (an `<a>` or a `<button>` drawn as a link).
 * `ui-text-link` marks it for ROW_LINKS, so a row around it can draw it as its title.
 */
export const TEXT_LINK = cx("ui-text-link text-[inherit]", LINK_UNDERLINE, LINK_SOFT_LINE);

/**
 * On a row (a select list's option, a table's row): its `ui-text-link`s, weight 500 with no
 * underline, underlined in the text's colour when the row or the link is hovered and when the
 * link has keyboard focus. Each rule names the link under the row, so it outweighs the link's own.
 */
export const ROW_LINKS = cx(
  "[&_.ui-text-link]:font-medium [&_.ui-text-link]:no-underline [&_.ui-text-link]:decoration-current",
  "[&:hover_.ui-text-link]:underline [&_.ui-text-link:focus-visible]:underline",
);
