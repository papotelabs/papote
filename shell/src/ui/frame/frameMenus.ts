// The frame's right-click menus, as data (ui/lib/contextMenu.ts draws them): a row of the All
// tabs list, a bell entry and the bell's head, a toast, an Activity row, a status bar item, an
// item of the right pane bar. Pure: what each item does is handed in, so the tests read the items
// alone. Every item is one a button or a command of the frame already does.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { OutcomeFilter } from "../../state/activity";
import { activityHref, entryHref, entryLink } from "../../state/bellLinks";
import { fmt } from "../../state/frameMenuStrings";
import { nt } from "../../state/notificationStrings";
import { tabt } from "../../state/tabStrings";
import { SEPARATOR, type MenuEntry } from "../lib/contextMenu";

/** Puts text on the clipboard (textMenu.ts's `copyText`, which says a refusal in a toast). */
export type Copy = (text: string) => void;

/** A row of the All tabs list: Show or Hide it in the strip | Reset order, greyed while the order is the plugins' own (`defaultOrder`). */
export function allTabsEntries(tab: { title: string; hidden: boolean; defaultOrder?: boolean }, act: { toggle: () => void; reset: () => void }): MenuEntry[] {
  return [
    tab.hidden
      ? { id: "show-tab", label: tabt("all.show", { title: tab.title }), icon: "eye", keys: "Space", run: act.toggle }
      : { id: "hide-tab", label: tabt("all.hide", { title: tab.title }), icon: "eye-off", keys: "Space", run: act.toggle },
    SEPARATOR,
    { id: "reset-tab-order", label: tabt("all.reset"), icon: "rotate-ccw", disabled: tab.defaultOrder === true, run: act.reset },
  ];
}

/** What opening a bell entry does: its conversation, a notice's workspace Activity, or a plugin's notification's link. */
export type EntryOpen = "open" | "activity" | "link";

/** An entry's opening: what it is, where it leads, and the words of its menu item and row. */
export interface EntryOpening {
  kind: EntryOpen;
  href: string;
  /** The item's label: Open conversation, See Activity, or the link's button label. */
  label: string;
}

/**
 * The entry's opening: a notice's See Activity, in its workspace; Open conversation for any other
 * with a conversation (a needs-you's waiting card is in it); a plugin's notification (no
 * conversation, a link button) follows its link, labelled as its button.
 */
export function entryOpenOf(n: NotificationParams): EntryOpening | null {
  if (n.kind === "notice") return n.workspace === undefined ? null : { kind: "activity", href: activityHref(n.workspace), label: nt("act.activity") };
  const href = entryHref(n);
  if (href === null) return null;
  if (n.conversation !== undefined) return { kind: "open", href, label: nt("act.open") };
  const link = entryLink(n);
  return link === null ? null : { kind: "link", href, label: link.label };
}

/**
 * What a press on the entry's row does in the bell: its opening, but not a notice whose buttons do
 * something else (Unlock…, Detect again): those are pressed for themselves.
 */
export function rowOpenOf(n: NotificationParams): EntryOpening | null {
  if (n.kind === "notice" && (n.secretStoreLocked === true || n.programMissing !== undefined)) return null;
  return entryOpenOf(n);
}

/** The row's accessible name: what pressing it does, then the entry's title. */
export function rowLabelOf(o: EntryOpening, title: string): string {
  if (o.kind === "link") return nt("row.link", { label: o.label, title });
  return nt(o.kind === "open" ? "row.open" : "row.activity", { title });
}

const OPEN_ICON: Record<EntryOpen, string | undefined> = { open: "arrow-right", activity: undefined, link: "arrow-right" };

/** A bell entry: Open conversation, See Activity or its link's label | Mark read (greyed once read), Remove (its x). */
export function bellEntryEntries(n: NotificationParams, act: { open: (href: string) => void; markRead: () => void; dismiss: () => void }): MenuEntry[] {
  const open = entryOpenOf(n);
  const entries: MenuEntry[] = [];
  if (open !== null) {
    entries.push({ id: `entry-${open.kind}`, label: open.label, icon: OPEN_ICON[open.kind], run: () => { act.open(open.href); } });
  }
  entries.push(
    SEPARATOR,
    { id: "entry-mark-read", label: fmt("bell.markRead"), icon: "check", disabled: n.read, run: act.markRead },
    { id: "entry-dismiss", label: fmt("bell.dismiss"), icon: "x", run: act.dismiss },
  );
  return entries;
}

/**
 * The bell's head: Mark all read, greyed with nothing unread under its workspace filter | Delete
 * all, greyed with nothing to delete there (their buttons' rules).
 */
export function bellHeadEntries(head: { unread: number; deletable: boolean }, act: { markAll: () => void; deleteAll: () => void }): MenuEntry[] {
  return [
    { id: "bell-mark-all", label: nt("bell.markAll"), disabled: head.unread === 0, run: act.markAll },
    SEPARATOR,
    { id: "bell-delete-all", label: nt("bell.deleteAll"), icon: "trash-2", disabled: !head.deletable, run: act.deleteAll },
  ];
}

/** A toast: Dismiss | Copy text. */
export function toastEntries(text: string, act: { dismiss: () => void; copy: Copy }): MenuEntry[] {
  return [
    { id: "toast-dismiss", label: fmt("toast.dismiss"), icon: "x", run: act.dismiss },
    SEPARATOR,
    { id: "toast-copy", label: fmt("toast.copy"), icon: "copy", disabled: text === "", run: () => { act.copy(text); } },
  ];
}

/** The filters an Activity row's menu offers, as the pane holds them. */
export interface ActivityFilterFacts {
  outcome: OutcomeFilter;
  plugin: string | null;
  /** The plugins of the pane's plugin filter, with their names. */
  plugins: readonly { id: string; name: string }[];
}

export interface ActivityActions {
  copy: Copy;
  setOutcome: (o: OutcomeFilter) => void;
  setPlugin: (id: string | null) => void;
}

const OUTCOMES: readonly { value: OutcomeFilter; key: "activity.outcome.all" | "activity.outcome.refused" | "activity.outcome.failed" | "activity.outcome.revoked" }[] = [
  { value: "all", key: "activity.outcome.all" },
  { value: "refused", key: "activity.outcome.refused" },
  { value: "failed", key: "activity.outcome.failed" },
  { value: "revoked", key: "activity.outcome.revoked" },
];

/**
 * An Activity row: Copy target, Copy reason (a refusal's or failure's) | Filter ▸ (the
 * outcomes | All plugins, each plugin of the pane's filter), the chosen ones checked.
 */
export function activityRowEntries(
  entry: { target: string; reason?: string },
  filters: ActivityFilterFacts,
  act: ActivityActions,
): MenuEntry[] {
  const entries: MenuEntry[] = [{ id: "copy-target", label: fmt("activity.copyTarget"), icon: "copy", run: () => { act.copy(entry.target); } }];
  const reason = entry.reason;
  if (reason !== undefined && reason !== "") entries.push({ id: "copy-reason", label: fmt("activity.copyReason"), run: () => { act.copy(reason); } });
  const filter: MenuEntry[] = OUTCOMES.map((o) => ({
    id: `outcome-${o.value}`,
    label: fmt(o.key),
    checked: filters.outcome === o.value,
    run: () => { act.setOutcome(o.value); },
  }));
  filter.push(SEPARATOR, { id: "plugin-all", label: fmt("activity.plugin.all"), checked: filters.plugin === null, run: () => { act.setPlugin(null); } });
  for (const p of filters.plugins) {
    filter.push({ id: `plugin-${p.id}`, label: p.name, checked: filters.plugin === p.id, run: () => { act.setPlugin(p.id); } });
  }
  entries.push(SEPARATOR, { id: "activity-filter", label: fmt("activity.filter"), items: filter });
  return entries;
}

/** Where a status item's settings are: a plugin's page, the workspace's, the notifications'. */
export type StatusSettings =
  | { kind: "plugin"; name: string }
  | { kind: "workspace" }
  | { kind: "notifications" };

function settingsLabel(s: StatusSettings): string {
  switch (s.kind) {
    case "plugin":
      return fmt("status.pluginSettings", { plugin: s.name });
    case "workspace":
      return fmt("status.workspaceSettings");
    case "notifications":
      return fmt("status.notificationSettings");
  }
}

/** A status item: its settings page. */
export function statusEntries(settings: StatusSettings, open: () => void): MenuEntry[] {
  return [{ id: "status-settings", label: settingsLabel(settings), icon: "settings", run: open }];
}

/** A failed plugin's item: Reload (its button) | its settings page. */
export function failedPluginEntries(name: string, act: { reload: () => void; busy: boolean; settings: () => void }): MenuEntry[] {
  return [
    { id: "reload-plugin", label: fmt("status.reload", { plugin: name }), icon: "refresh-cw", disabled: act.busy, run: act.reload },
    SEPARATOR,
    ...statusEntries({ kind: "plugin", name }, act.settings),
  ];
}

/**
 * An item of the right pane bar: Show it, or Hide it while shown (its click) | Collapse to the
 * bar, while another pane is shown.
 */
export function railEntries(pane: { label: string; shown: boolean; open: boolean }, act: { toggle: () => void; collapse: () => void }): MenuEntry[] {
  const entries: MenuEntry[] = [
    pane.shown
      ? { id: "rail-hide", label: fmt("rail.hide", { pane: pane.label }), icon: "eye-off", run: act.toggle }
      : { id: "rail-show", label: fmt("rail.show", { pane: pane.label }), icon: "eye", run: act.toggle },
  ];
  if (pane.open && !pane.shown) entries.push(SEPARATOR, { id: "rail-collapse", label: fmt("rail.collapse"), icon: "arrow-right-to-line", run: act.collapse });
  return entries;
}
