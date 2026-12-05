/**
 * The tab's insets. The shell draws the Files tab edge to edge, so the rows that would touch an
 * edge or the splitter pad themselves; the tree lists, the code editor and the Markdown run to
 * the edges (the tree rows and the Markdown have their own inset).
 */

/** A head row: the file pane's head. (The Explorer | Search tabs run to the edges, unpadded.) */
export const HEAD = { padInline: 3, padBlock: 2 } as const;

/** A row or text beside an edge: toolbars, fields, notes and messages. */
export const EDGE = { padInline: 3 } as const;

/** The block under the Explorer | Search tabs (a side's toolbar or search field): close under them. */
export const SIDE_TOP = { padInline: 3, padBlock: 1 } as const;
