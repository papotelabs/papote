// Where the shell keeps what the person set in a widget it draws for a plugin view (the editor, the
// diff, the log, the terminal): by the workspace, the plugin and what the view names (a document,
// a log, a session), in the kept stores of state/kept.ts. A view's worker stops as soon as its
// tab, pane or card is left, so the view cannot keep it; the shell does. A widget drawn in a
// conversation's card keeps nothing: the card may be a secret conversation's, whose nothing may
// reach the browser's storage.

/** What a widget knows of the view it is drawn in (remoteCtx.ts's Ctx). */
export interface KeptOwner {
  workspace: string;
  plugin: string;
  /** `"<slot>:<id>"` of where the view is mounted. */
  view: string;
}

/** The longest id a view's name may give a kept id; a longer one keeps nothing. */
const MAX_NAME = 512;

/**
 * The kept id of what the view names `name` (`<slug>/<plugin>/<name>`, a workspace store's id), or
 * null when nothing is kept: no workspace, plugin or name, a name too long, or a view in a
 * conversation's card.
 */
export function keptIdOf(owner: KeptOwner, name: string): string | null {
  if (owner.workspace === "" || owner.plugin === "" || name === "" || name.length > MAX_NAME) return null;
  if (owner.view.startsWith("conversation.")) return null;
  return `${owner.workspace}/${owner.plugin}/${name}`;
}

/** A short, stable name for a long text (FNV-1a, 32 bits, in hex): a diff's sides. */
export function shortHash(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i += 1) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(16).padStart(8, "0");
}
