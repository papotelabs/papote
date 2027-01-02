// The one `shell.menu` open at a time (wiki: Plugin manifest, "shell.menu"): where it opened
// (a place, the item's facts, the plugin whose view or tab it opened on) and what picking an
// item does. Drawn by ui/plugins/ShellMenu.tsx; opened by a header tab, a pane's head, and a
// view's node with `menu` (a `ui-tab`, a `ui-stack` or `ui-row`).

import type { CommandEntry } from "@bindings/CommandEntry";
import type { PluginRunResult } from "@bindings/PluginRunResult";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createSignal } from "solid-js";
import { unwrap } from "solid-js/store";
import { readPluginError } from "../api/errorData";
import { isRecord } from "../api/patch";
import { RpcFailure, codes } from "../api/rpc";
import { personActedFor } from "../api/trustedInput";
import { GESTURE_MS, noteCommandInput } from "../capture/grant";
import { linkOwners, deliverViewEvent, pluginTabs, viewersFor, type MenuItem } from "./plugins";
import { callPlugin } from "./plugins";
import { keepShellParams, tabHref } from "./pluginAddress";
import { connection, messageOf, workspaces } from "./client";
import { runMenuCopy } from "./menuCopy";
import { currentPlace, navigate } from "./router";
import { statusLinkRoute } from "./statusLink";
import { toasts } from "./toasts";

export interface MenuRequest {
  workspace: string;
  /** The place, as `normalizePlace` writes it (`pane:git:changes/item`, `files.tree-row`). */
  place: string;
  /** The facts of the item it opened on, passed to handlers and matched by `when.context`. */
  context: Record<string, unknown>;
  /** The plugin whose view or tab it opened on: its block comes first. */
  owner: string | null;
  /** Where to draw it, in window pixels. */
  at: { x: number; y: number };
  /** Gets the focus back when the menu closes. */
  returnFocus: HTMLElement | null;
  /** The shell's own items, before the plugins' blocks (a header tab's Move left, Hide tab). */
  shellItems?: readonly ShellMenuItem[];
  /** `prepared`: a wand's list, the place's presets only. */
  only?: "prepared";
  /** Called once a preset picked in it has opened its conversation (the New-conversation form closes). */
  onStarted?: () => void;
  /** With `only: "prepared"`: the shell's own items drawn first, above the presets (the New menu's New conversation and New secret conversation). */
  newItems?: readonly ShellMenuItem[];
  /** With `only: "prepared"`: no presets, only `newItems` (the place's button is switched off in Settings). */
  noPrepared?: boolean;
}

/** An item the shell puts in a `shell.menu` itself. */
export interface ShellMenuItem {
  /** Its `data-menu-item`: `shell.<id>`. */
  id: string;
  label: string;
  icon?: string;
  /** Shown only (`Alt+Shift+←`). */
  keys?: string;
  disabled?: boolean;
  /** A second line under the label. */
  detail?: string;
  /** `warning`: drawn in the warning tone (the New menu's secret conversation). */
  tone?: "warning";
  run: () => void;
}

const [request, setRequest] = createSignal<MenuRequest | null>(null);
export const menuRequest = request;

/** Opens the shell's menu, replacing one already open. */
export function openShellMenu(r: MenuRequest): void {
  setRequest(r);
}

/** Closes it; focus goes back to where it opened from. */
export function closeShellMenu(): void {
  const r = request();
  setRequest(null);
  if (r?.returnFocus?.isConnected) r.returnFocus.focus();
}

/** A menu's facts from a node's `menuContext`: a copy of an object (factsOf), else none. */
export function menuContextOf(value: unknown): Record<string, unknown> {
  return isRecord(value) ? factsOf(value) : {};
}

/**
 * A deep copy of facts taken now: a view's store moves on while its menu is open, and the item
 * chosen must run with the facts it was opened with. None when they cannot be copied.
 */
export function factsOf(value: Readonly<Record<string, unknown>>): Record<string, unknown> {
  try {
    return structuredClone(unwrap(value));
  } catch {
    return {};
  }
}

/** What failed, in words: a handler's own refusal as the plugin wrote it, without the core's "plugin error <code>:". */
function reasonOf(error: unknown): string {
  const said = error instanceof RpcFailure && error.code === codes.pluginError ? readPluginError(error.data)?.message.trim() : undefined;
  return said === undefined || said === "" ? messageOf(error) : said;
}

/** Errors of menu actions are said in a toast, signed by the plugin. */
const owner = {};
function failed(plugin: string, error: unknown): void {
  toasts.pushView(owner, null, plugin, { text: reasonOf(error), tone: "danger", cause: reasonOf(error) }, null);
}

/**
 * Follows the `route` a handler answered (`plugin.runCommand`, `plugin.runMenuItem`): the core
 * built and checked it; the shell keeps its own parameters (`c`, `rpane`…), as when a view
 * navigates, but those the route sets (its `pane`) and a worktree of another workspace
 * (`keepShellParams`).
 */
function follow(result: PluginRunResult): void {
  if (result.route === undefined) return;
  const to = statusLinkRoute(result.route);
  if (to === null) throw new Error("The plugin answered an address Papote cannot open.");
  navigate(keepShellParams(to, currentPlace()));
}

/**
 * How a command was run, as an `event` command's notice says it: a key (the keymap) or the
 * palette (a menu item counts as the palette: both are a choice in a list). `global` is the
 * desktop app's system-wide key (state/globalKeys.ts), whose notice also carries the handle of
 * the screen it captured.
 */
export type CommandSource = "key" | "palette" | "global";

/**
 * The notice an `event` command sends its plugin's views: `{ source, capture? }`, after the facts
 * its caller adds (`extra`: a pill's action adds `{ item }`), which never replace those two.
 */
export function commandViewEvent(source: CommandSource, capture?: string, extra: Readonly<Record<string, unknown>> = {}): Record<string, unknown> {
  return capture === undefined ? { ...extra, source } : { ...extra, source, capture };
}

/**
 * Runs a plugin's command: its `link` (an in-app route, checked as a status link is), its
 * `handler` through `plugin.runCommand`, following the route it answers, or its `event`, sent
 * to the plugin's own running views as a notice (no backend is involved), with `eventFacts` (the
 * `context` stays the handler's alone). A link, like a handler's route, keeps the shell's own
 * parameters (`c`, `pane`…).
 */
export async function runCommand(
  workspace: string,
  plugin: PluginView,
  command: CommandEntry,
  context: Record<string, unknown> = {},
  source: CommandSource = "palette",
  capture?: string,
  eventFacts?: Readonly<Record<string, unknown>>,
): Promise<void> {
  // The person's press that ran it is an input of this plugin's views, which did not hear it: a
  // capture the command opens ("Take a screenshot" from the palette or its shortcut) may start.
  if (personActedFor(plugin.id, GESTURE_MS)) noteCommandInput(plugin.id);
  if (command.event !== undefined) {
    deliverViewEvent(workspace, plugin.id, command.event, commandViewEvent(source, capture, eventFacts));
    return;
  }
  if (command.link !== undefined) {
    const to = statusLinkRoute(command.link);
    if (to !== null) navigate(keepShellParams(to, currentPlace()));
    else failed(plugin.name, new Error(`The command “${command.title}” has no address Papote can open.`));
    return;
  }
  if (command.handler === undefined) return;
  try {
    follow(await connection.request("plugin.runCommand", { workspace, plugin: plugin.id, command: command.id, context }));
  } catch (error) {
    failed(plugin.name, error);
  }
}

/** What picking an item needs of the menu it was in: a `shell.menu` open, or a menu the shell draws itself (a conversation's). */
export type MenuRun = Pick<MenuRequest, "workspace" | "place" | "context">;

/**
 * Picks a menu item that is not a submenu: its command (`plugin.runCommand`), or its handler
 * through `plugin.runMenuItem`, following the route either answers.
 */
export async function runMenuItem(r: MenuRun, item: MenuItem): Promise<void> {
  if (item.entry.copy !== undefined) {
    // Started before any await: the browser wants the clipboard write inside the click.
    const folder = workspaces.list.find((w) => w.slug === r.workspace)?.folder;
    const failure = await runMenuCopy(item.entry.copy, r.context, folder, item.plugin.host, navigator.clipboard);
    if (failure !== null) failed(item.plugin.name, new Error(failure.message));
    return;
  }
  if (item.command) {
    await runCommand(r.workspace, item.plugin, item.command, r.context);
    return;
  }
  if (item.entry.handler === undefined) return;
  try {
    const params = { workspace: r.workspace, plugin: item.plugin.id, item: item.entry.id, place: r.place, context: r.context };
    follow(await connection.request("plugin.runMenuItem", params));
  } catch (error) {
    failed(item.plugin.name, error);
  }
}

/** One entry of a submenu. `run` is null for one that cannot be picked. */
export interface SubItem {
  key: string;
  title: string;
  icon: string | null;
  run: (() => void) | null;
}

const MAX_SUB_ITEMS = 50;
const MAX_TITLE = 120;

/**
 * `core:viewers`: the viewers matching the item (its `path`, `name`, `mime` facts), best first,
 * then **Open as text**. Each opens the file in the tab of the `file:` links' owner with the
 * one-off hint `?viewer=<plugin>.<id>` (`?viewer=text` for the text editor).
 */
export function viewerSubmenu(snapshot: PluginsSnapshot | undefined, r: MenuRequest): SubItem[] {
  const path = typeof r.context.path === "string" ? r.context.path : null;
  const name = typeof r.context.name === "string" ? r.context.name : (path?.split("/").pop() ?? "");
  const mime = typeof r.context.mime === "string" ? r.context.mime : "";
  const files = linkOwners(snapshot).get("file");
  const tab = files ? pluginTabs(snapshot).find((t) => t.plugin.id === files.plugin.id) : undefined;
  const open = (viewer: string) => {
    if (!tab || path === null) return null;
    const href = tabHref(r.workspace, tab.segment, path.split("/").filter((p) => p !== ""), { viewer });
    return () => { navigate(href); };
  };
  const items: SubItem[] = viewersFor(snapshot, path === null ? { name, mime } : { name, path, mime }).map((v) => ({
    key: v.key,
    title: v.viewer.title,
    icon: v.viewer.icon ?? null,
    run: open(v.key),
  }));
  items.push({ key: "text", title: "Open as text", icon: "file-text", run: open("text") });
  return items;
}

/**
 * A handler's submenu: it answers `[{ title, icon?, handler, args? }]` for
 * `{ workspace, place, context, item }`; picking one calls its `handler` with the same and `args`.
 * Malformed entries are left out; at most MAX_SUB_ITEMS.
 */
export async function handlerSubmenu(r: MenuRequest, item: MenuItem): Promise<SubItem[]> {
  const handler = item.entry.submenu;
  if (handler === undefined) return [];
  const base = { workspace: r.workspace, place: r.place, context: r.context, item: item.entry.id };
  const answer = await callPlugin(r.workspace, item.plugin.id, handler, base);
  if (!Array.isArray(answer)) throw new Error(`${item.plugin.name} answered no list for “${item.title}”.`);
  const out: SubItem[] = [];
  answer.slice(0, MAX_SUB_ITEMS).forEach((raw: unknown, index) => {
    if (!isRecord(raw) || typeof raw.title !== "string" || raw.title.trim() === "" || typeof raw.handler !== "string" || raw.handler === "") return;
    const sub = raw.handler;
    const args = isRecord(raw.args) ? raw.args : {};
    out.push({
      key: `${index}`,
      title: raw.title.trim().slice(0, MAX_TITLE),
      icon: typeof raw.icon === "string" ? raw.icon : null,
      run: () => {
        callPlugin(r.workspace, item.plugin.id, sub, { ...base, args }).catch((error: unknown) => { failed(item.plugin.name, error); });
      },
    });
  });
  return out;
}
