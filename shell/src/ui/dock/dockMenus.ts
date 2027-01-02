// The right-click menus of the conversation side, as data (ui/lib/contextMenu.ts draws them): the
// open conversation's header, a message, a command step, an image, the agent chip, a tag, the
// empty list. Pure: what each item does is handed in, so the tests read the items alone. The list
// rows' menu is drawn by RowMenu.tsx with the ⋯ menu's items (ConversationMenu.tsx).

import type { EndAction } from "@bindings/EndAction";
import { leadsSomewhere, type ConversationOffers, type StateAction, type StateOffer } from "../../state/conversationMenu";
import type { PluginItem } from "../../state/conversationPluginItems";
import { dmt, dmtCount } from "../../state/dockMenuStrings";
import { et } from "../../state/endStrings";
import { SEPARATOR, type MenuEntry } from "../lib/contextMenu";

/** What of a conversation an item copied, for the toast that says so (conversationCopy.ts). */
export type Copied = "link" | "id" | "messageLink";

/**
 * Puts text on the clipboard (textMenu.ts's `copyText`, which says a refusal in a toast). An item
 * that names what it `copied` has its caller say so once it worked: nothing else on the screen
 * changes.
 */
export type Copy = (text: string, copied?: Copied) => void;

/**
 * What each state item says, and its icon: the ⋯ menu's, the row menu's, the header's and the
 * composer's buttons. Done and End read as acts (a circled tick, a stop sign), not as a ticked and
 * an unticked box.
 */
export const STATE_ITEM: Record<StateAction, { label: string; icon: string }> = {
  done: { label: dmt("state.done"), icon: "circle-check" },
  reopen: { label: dmt("state.reopen"), icon: "undo-2" },
  ended: { label: dmt("state.ended"), icon: "circle-stop" },
};

/**
 * An end action's item: its title, with an ellipsis when it opens the end dialog (none for one that
 * ends at once, state/endNow.ts), its icon, red when it destroys work.
 */
export function endItem(action: EndAction): { label: string; icon: string; danger: boolean } {
  const label = action.immediate === true ? action.title : et("item", { title: action.title });
  return { label, icon: action.icon ?? "circle-stop", danger: action.danger === true };
}

/**
 * The whole address of a conversation (the `/c/<id>` entry address, wiki: URL format), or of one
 * of its messages (`#<message id>`, which starts `m_`), on this window's `origin`.
 */
export function conversationLink(origin: string, id: string, message?: string): string {
  const url = new URL(`/c/${encodeURIComponent(id)}`, origin);
  if (message !== undefined) url.hash = message;
  return url.href;
}

/** Copy link, Copy id: the row menu's last group, and the header's. */
export function copyConversationEntries(link: string, id: string, copy: Copy): MenuEntry[] {
  return [
    { id: "copy-link", label: dmt("copy.link"), icon: "link", run: () => { copy(link, "link"); } },
    { id: "copy-id", label: dmt("copy.id"), icon: "copy", run: () => { copy(id, "id"); } },
  ];
}

/** What the header's items do: those of the ⋯ menu. */
export interface HeadActions {
  /** Answers the turn-failed card of an interrupted conversation with Resume (`conversation.resume`). */
  resume: () => void;
  fullView: () => void;
  move: () => void;
  /** Points the tabs at the worktree of the offer (`offers.worktree`), or back at the main checkout. */
  worktree: (slug: string | null) => void;
  /** Compact with the conversation's model; Compact with… opens the model picker. */
  compact: () => void;
  compactWith: () => void;
  /** Opens the confirmation to learn from it (state/learn.ts). */
  learn: () => void;
  /** Saves it to a file (state/conversationExportToast.ts). */
  exportFile: () => void;
  setState: (offer: StateOffer) => void;
  /** Opens the end dialog of one of its folder's end actions (state/conversationEnd.ts). */
  end: (action: EndAction) => void;
  /** Opens the rename dialog. */
  rename: () => void;
  /** Opens the tags dialog (TagsDialog.tsx). */
  editTags: () => void;
  /**
   * Opens the tools it has (ToolsDialog.tsx), with how many were changed here; left out where the
   * conversation shows no agent chip (an automated run), which never had them.
   */
  tools?: { changed: number; open: () => void };
  remove: () => void;
}

/** Tools…'s words: its label, and its detail when tools were changed here ("2 changed"). */
export function toolsItem(changed: number): { label: string; detail: string | undefined } {
  return { label: dmt("item.tools"), detail: changed > 0 ? dmtCount("item.tools.changed", changed) : undefined };
}

/**
 * The header's menu: the ⋯ menu's shared items (Open in full view, Show its worktree in the tabs, Move to a workspace… | Rename…,
 * Edit tags…, Tools…, the state items | Compact, Compact with…, Learn, Export conversation | Delete conversation), then Copy link, Copy id.
 * `lent`: what the plugins of its workspace lend it (state/conversationPluginItems.ts), each
 * group under a line of its own, after the items that lead somewhere and before Rename….
 */
export function headEntries(
  offers: ConversationOffers,
  act: HeadActions,
  link: string,
  id: string,
  copy: Copy,
  lent: readonly (readonly PluginItem[])[] = [],
): MenuEntry[] {
  const entries: MenuEntry[] = [];
  if (offers.resume) entries.push({ id: "resume", label: dmt("item.resume"), icon: "play", detail: dmt("item.resume.detail"), run: act.resume });
  if (offers.resume && leadsSomewhere(offers)) entries.push(SEPARATOR);
  if (offers.fullView) entries.push({ id: "open-full-view", label: dmt("item.fullView"), icon: "maximize-2", run: act.fullView });
  const wt = offers.worktree;
  if (wt !== null) {
    entries.push({
      id: "worktree",
      label: dmt(wt.shown ? "item.worktreeMain" : "item.worktreeShow"),
      icon: "folder-git-2",
      run: () => { act.worktree(wt.shown ? null : wt.slug); },
    });
  }
  if (offers.move) entries.push({ id: "move", label: dmt("item.move"), icon: "arrow-right", run: act.move });
  // A plugin's item as it is: its id, title, icon, keys and danger are the fields of a menu action.
  for (const group of lent) entries.push(SEPARATOR, ...group);
  entries.push(SEPARATOR, {
    id: "rename",
    label: dmt("item.rename"),
    icon: "pencil",
    detail: offers.renameWhy ?? undefined,
    disabled: offers.renameWhy !== null,
    run: act.rename,
  }, {
    id: "edit-tags",
    label: dmt("item.tags"),
    icon: "tag",
    detail: offers.tagsWhy ?? undefined,
    disabled: offers.tagsWhy !== null,
    run: act.editTags,
  });
  const tools = act.tools;
  if (tools !== undefined) entries.push({ id: "tools", icon: "tools", ...toolsItem(tools.changed), run: tools.open });
  for (const offer of offers.states) {
    entries.push({
      id: `state-${offer.action}`,
      label: STATE_ITEM[offer.action].label,
      icon: STATE_ITEM[offer.action].icon,
      detail: offer.why ?? offer.detail,
      disabled: offer.why !== null,
      run: () => { act.setState(offer); },
    });
  }
  for (const action of offers.ends) {
    const item = endItem(action);
    entries.push({ id: `end-${action.id}`, label: item.label, icon: item.icon, danger: item.danger, run: () => { act.end(action); } });
  }
  const compactOff = offers.compactWhy !== null;
  entries.push(
    SEPARATOR,
    { id: "compact", label: dmt("item.compact"), icon: "shrink", detail: offers.compactWhy ?? undefined, disabled: compactOff, run: act.compact },
    { id: "compact-with", label: dmt("item.compactWith"), icon: "shrink", detail: offers.compactWhy ?? undefined, disabled: compactOff, run: act.compactWith },
    { id: "learn", label: dmt("item.learn"), icon: "graduation-cap", detail: offers.learnWhy ?? undefined, disabled: offers.learnWhy !== null, run: act.learn },
    { id: "export", label: dmt("item.export"), icon: "download", run: act.exportFile },
    SEPARATOR,
    {
      id: "delete",
      label: dmt("item.delete"),
      icon: "trash-2",
      danger: true,
      detail: offers.deleteWhy ?? undefined,
      disabled: offers.deleteWhy !== null,
      run: act.remove,
    },
    SEPARATOR,
    ...copyConversationEntries(link, id, copy),
  );
  return entries;
}

/** A message's text: as shown (`text`, a link chip's words), as written (`markdown`), and its link. */
export interface MessageCopies {
  text: string;
  markdown: string;
  link: string;
}

/** Copy text, Copy as Markdown | Copy link to message. */
export function messageEntries(m: MessageCopies, copy: Copy): MenuEntry[] {
  const none = m.markdown.trim() === "";
  const why = none ? dmt("noText") : undefined;
  return [
    { id: "copy-text", label: dmt("copy.text"), icon: "copy", disabled: none, detail: why, run: () => { copy(m.text); } },
    { id: "copy-markdown", label: dmt("copy.markdown"), icon: "file-text", disabled: none, detail: why, run: () => { copy(m.markdown); } },
    SEPARATOR,
    { id: "copy-message-link", label: dmt("copy.messageLink"), icon: "link", run: () => { copy(m.link, "messageLink"); } },
  ];
}

/** Copy command, Copy output | Show output or Hide output, as the viewer is. */
export function commandEntries(
  f: { command: string; open: boolean },
  act: { copyCommand: () => void; copyOutput: () => void; toggle: () => void },
): MenuEntry[] {
  return [
    { id: "copy-command", label: dmt("copy.command"), icon: "square-terminal", run: act.copyCommand },
    { id: "copy-output", label: dmt("copy.output"), icon: "copy", run: act.copyOutput },
    SEPARATOR,
    f.open
      ? { id: "hide-output", label: dmt("output.hide"), icon: "eye-off", run: act.toggle }
      : { id: "show-output", label: dmt("output.show"), icon: "eye", run: act.toggle },
  ];
}

/** Open | Copy image | Remove (a draft's only: `remove` left out on a sent message's). */
export function imageEntries(act: { open: (() => void) | null; copy: (() => void) | null; remove?: () => void }): MenuEntry[] {
  const entries: MenuEntry[] = [
    { id: "image-open", label: dmt("image.open"), icon: "maximize-2", disabled: act.open === null, run: () => { act.open?.(); } },
    SEPARATOR,
    { id: "image-copy", label: dmt("copy.image"), icon: "copy", disabled: act.copy === null, run: () => { act.copy?.(); } },
  ];
  const remove = act.remove;
  if (remove) entries.push(SEPARATOR, { id: "image-remove", label: dmt("image.remove"), icon: "x", danger: true, run: remove });
  return entries;
}

/** Copy name: the agent chip's and its panel's. */
export function nameEntries(name: string, copy: Copy): MenuEntry[] {
  return [{ id: "copy-name", label: dmt("copy.name"), icon: "copy", run: () => { copy(name); } }];
}

/**
 * Copy tag, as `#tag`; then Remove tag when `remove` is given (a conversation's tag), disabled
 * with `why` when its tags cannot be edited now (state/conversationTags.ts's `tagsWhy`).
 */
export function tagEntries(tag: string, copy: Copy, remove?: { why: string | null; run: () => void }): MenuEntry[] {
  const entries: MenuEntry[] = [{ id: "copy-tag", label: dmt("copy.tag"), icon: "copy", run: () => { copy(`#${tag}`); } }];
  if (remove) {
    entries.push({
      id: "remove-tag",
      label: dmt("tag.remove"),
      icon: "x",
      detail: remove.why ?? undefined,
      disabled: remove.why !== null,
      run: remove.run,
    });
  }
  return entries;
}

/** The empty list's: New conversation, as its button. */
export function emptyListEntries(start: () => void): MenuEntry[] {
  return [{ id: "new-conversation", label: dmt("new"), icon: "plus", run: start }];
}
