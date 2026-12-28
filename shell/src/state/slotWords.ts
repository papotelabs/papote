// What a plugin lends each slot, in a person's words, one and many (the store page's "What it
// adds", a plugin page's "What it lends", the add card's chips): Papote's own slots and those the
// bundled plugins offer (Files' editor, Dashboard, Security). A slot not listed is another
// plugin's, named by that plugin (pluginCountStrings.ts's slotOfText): never by its id.

export interface SlotWords {
  one: string;
  many: string;
  /** A Lucide icon name (Glyph). */
  icon: string;
}

const w = (one: string, many: string, icon: string): SlotWords => ({ one, many, icon });
/** A contribution to Files' code editor. */
const editor = (one: string, many: string): SlotWords => w(one, many, "file-code");

export const SLOT_WORDS: Readonly<Record<string, SlotWords>> = {
  "shell.tab": w("tab", "tabs", "kanban"),
  "shell.pane": w("pane", "panes", "folder"),
  "shell.status": w("status item", "status items", "circle-play"),
  "shell.widget": w("widget", "widgets", "square"),
  "shell.command": w("command", "commands", "square-terminal"),
  "shell.menu": w("menu item", "menu items", "menu"),
  "shell.search": w("search source", "search sources", "search"),
  "shell.link": w("link scheme", "link schemes", "share-2"),
  "shell.fence": w("code block drawing", "code block drawings", "image"),
  "shell.viewer": w("file viewer", "file viewers", "eye"),
  "conversation.card": w("card", "cards", "square"),
  "conversation.workingFolder": w("working-folder handler", "working-folder handlers", "folder"),
  "dashboard.panel": w("Dashboard panel", "Dashboard panels", "layout-dashboard"),
  "security.container": w("container check for Security", "container checks for Security", "plug"),
  "files.symbols": w("symbol search for Files", "symbol searches for Files", "search"),
  "files.tree.decorations": w("file tree marker", "file tree markers", "folder"),
  "files.save.transform": w("on-save step for Files", "on-save steps for Files", "file-code"),
  "files.editor.diagnostics": editor("problem checker for the editor", "problem checkers for the editor"),
  "files.editor.gutter": editor("gutter marker for the editor", "gutter markers for the editor"),
  "files.editor.changes": editor("change marker for the editor", "change markers for the editor"),
  "files.editor.hover": editor("hover card for the editor", "hover cards for the editor"),
  "files.editor.definition": editor("go to definition for the editor", "go to definitions for the editor"),
  "files.editor.type-definition": editor("go to type definition for the editor", "go to type definitions for the editor"),
  "files.editor.implementation": editor("go to implementation for the editor", "go to implementations for the editor"),
  "files.editor.references": editor("find references for the editor", "find references for the editor"),
  "files.editor.completion": editor("code completion for the editor", "code completions for the editor"),
  "files.editor.signature": editor("signature help for the editor", "signature helps for the editor"),
  "files.editor.rename": editor("rename for the editor", "renames for the editor"),
  "files.editor.actions": editor("quick fix source for the editor", "quick fix sources for the editor"),
  "files.editor.symbols": editor("outline for the editor", "outlines for the editor"),
  "files.editor.highlights": editor("uses highlighter for the editor", "uses highlighters for the editor"),
  "files.editor.format": editor("formatter for the editor", "formatters for the editor"),
  "files.editor.inlay-hints": editor("inlay hint source for the editor", "inlay hint sources for the editor"),
  "files.editor.folding": editor("folding source for the editor", "folding sources for the editor"),
};

/** A slot's words, from own keys only: a manifest's `constructor` slot is unknown, not Object's. */
export function slotWords(slot: string): SlotWords | undefined {
  return Object.hasOwn(SLOT_WORDS, slot) ? SLOT_WORDS[slot] : undefined;
}

/** The plugin that offers a slot no table names: the id before its first dot (`demo.face` → `demo`). */
export function slotOwner(slot: string): string {
  const dot = slot.indexOf(".");
  return dot > 0 ? slot.slice(0, dot) : slot;
}
