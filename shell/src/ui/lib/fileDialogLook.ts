// The FileDialog's looks (FileDialog.tsx): its body, path row, breadcrumbs, the list's place and
// its notes, and the footer.

export const BODY = "ui-file-dialog flex flex-col gap-3";
export const PATH_ROW = "flex items-center gap-2 [&_.ui-text-field]:flex-1 [&_.ui-text-field]:min-inline-0 [&_.ui-text-field]:font-mono [&_.ui-text-field[aria-invalid=true]]:border-bad-text";
export const CRUMBS = "m-0 flex list-none flex-wrap items-center gap-[2px] p-0 text-xs [&_.ui-button]:max-inline-[14rem] [&_.ui-button]:truncate";
export const CRUMB_SEP = "text-muted rtl:-scale-x-100";
/**
 * The list's place: one height whatever the folder, so the dialog does not jump. In a short window
 * it is the window less what the dialog draws around it (about 25rem), so Cancel and Choose stay in view.
 */
export const PLACE = "flex flex-col block-[min(24rem,100dvh_-_25rem)] min-block-[9rem] min-inline-0 rounded-sm border border-border bg-surface [--list-min:4.5rem]";
export const PLACE_NOTE = "m-auto flex items-center gap-2 p-4 text-center text-sm text-muted";
export const PLACE_ERROR = "m-auto max-inline-[28rem] p-4 text-center text-sm text-bad-text";
export const ROW_META = "text-xs text-muted tabular-nums";
/** One line: the hidden entries' check box, what the folder holds (or why Choose is off), then the buttons. */
export const FOOT = "flex flex-wrap items-center gap-x-4 gap-y-2";
export const HIDDEN = "flex-none text-muted";
export const STATUS = "m-0 min-inline-[6rem] flex-1 text-xs text-muted";
export const ACTIONS = "ms-auto flex gap-2";
