// The workspace menu (wiki: App shell and workspace, The workspace menu): one per place (Home's
// cards, the header's switcher), opened at the pointer on a right-click or below the focused item
// for the Menu key and Shift+F10, as the conversation rows' menu is (ui/dock/RowMenu.tsx). Its
// Rename… and Delete… open dialogs; closing any of them gives focus back to the item it opened
// on, or to `fallback` when that item has left the page (a deleted workspace's card). The
// dialogs' calls and what they say of a failure are here too, pure, so they are tested without a
// page.

import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceCreateField } from "@bindings/WorkspaceCreateField";
import type { WorkspaceDeleteParams } from "@bindings/WorkspaceDeleteParams";
import { createSignal } from "solid-js";
import { readWorkspaceDeleteRefusal, workspaceCreateField } from "../api/errorData";
import { RpcFailure, codes } from "../api/rpc";
import { titleOrUntitled } from "./conversationStrings";
import type { HostOs } from "./unusable";
import { withoutTrailingDots } from "./trailingDots";
import { listText } from "./catalog";
import { wt, wtCount } from "./workspaceStrings";

/** What focus can go back to: an element, in the page. */
export interface Focusable {
  readonly isConnected: boolean;
  focus(): void;
}

export interface MenuTarget<E extends Focusable> {
  slug: string;
  /** The window point it opens at. */
  at: { x: number; y: number };
  /** The item it opened on: placed near it, and focused again as it closes. */
  from: E;
}

export type WorkspaceMenuView = "closed" | "menu" | "rename" | "delete";

/**
 * The menu's state: which workspace it is about and what shows. The target outlives the closing,
 * so the menu and its dialogs stay mounted while they close and give focus back. Call inside a
 * reactive owner (a component).
 */
export function createWorkspaceMenuModel<E extends Focusable>(fallback: () => Focusable | undefined = () => undefined) {
  const [target, setTarget] = createSignal<MenuTarget<E> | null>(null);
  const [view, setView] = createSignal<WorkspaceMenuView>("closed");
  const open = (t: MenuTarget<E>) => {
    setTarget(() => t);
    setView("menu");
  };
  /** An item that opens a dialog moves the view on: the menu's own closing then leaves it. */
  const show = (next: "rename" | "delete") => { setView(next); };
  /** The menu closed by itself (an item chosen, Escape, a press outside): only a menu still open closes. */
  const menuClosed = () => { if (view() === "menu") setView("closed"); };
  /** A dialog closed: focus goes back to the item, or to `fallback` once that item is gone. */
  const close = () => {
    setView("closed");
    const from = target()?.from;
    if (from?.isConnected === true) from.focus();
    else fallback()?.focus();
  };
  return { target, view, open, show, menuClosed, close };
}

/** The whole address of a workspace, for Copy link: this window's origin and `/w/<slug>`. */
export function workspaceLink(origin: string, href: string): string {
  return new URL(href, origin).href;
}

/**
 * A folder's path cut before its last name, for a line that cuts its middle when long:
 * `["C:\\projects", "\\papote"]`. The whole path first when it has one name.
 */
export function pathEnds(path: string): [string, string] {
  let end = path.length;
  while (end > 1 && (path[end - 1] === "/" || path[end - 1] === "\\")) end -= 1;
  const whole = path.slice(0, end);
  const at = Math.max(whole.lastIndexOf("/"), whole.lastIndexOf("\\"));
  return at <= 0 ? [path, ""] : [whole.slice(0, at), whole.slice(at)];
}

/** A name as the server takes it, trimmed; `null` when nothing is left. */
export function cleanName(text: string): string | null {
  const name = text.trim();
  return name === "" ? null : name;
}

export type FormOutcome<T> = { kind: "done"; value: T } | { kind: "invalid"; error: string } | { kind: "failed"; error: string };

/** What a failed call says: the server's message as it is, or the shell's words for no answer. */
type Explain = (error: unknown) => string;

/** Renames `slug` to the trimmed `text`; an empty name is refused before any call. */
export async function submitRename(
  slug: string,
  text: string,
  rename: (slug: string, name: string) => Promise<Workspace>,
  explain: Explain,
): Promise<FormOutcome<Workspace>> {
  const name = cleanName(text);
  if (name === null) return { kind: "invalid", error: wt("name.empty") };
  try {
    return { kind: "done", value: await rename(slug, name) };
  } catch (error) {
    return { kind: "failed", error: explain(error) };
  }
}

/** New workspace's outcome: a refusal about one field (`refused`) is the person's input, said under it. */
export type CreateOutcome = FormOutcome<Workspace> | { kind: "refused"; field: WorkspaceCreateField; error: string };

/** Creates a workspace named `name`, in the trimmed `folder` when one is typed. */
export async function submitCreate(
  nameText: string,
  folderText: string,
  create: (name: string, folder: string | null) => Promise<Workspace>,
  explain: Explain,
): Promise<CreateOutcome> {
  const name = cleanName(nameText);
  if (name === null) return { kind: "invalid", error: wt("name.empty") };
  const folder = folderText.trim();
  try {
    return { kind: "done", value: await create(name, folder === "" ? null : folder) };
  } catch (error) {
    const at = workspaceCreateField(error);
    return at === null ? { kind: "failed", error: explain(error) } : { kind: "refused", field: at.field, error: explain(error) };
  }
}

/** A conversation's name in a refusal: its title, or words for one without (or not listed). */
export function conversationName(id: string, conversations: Record<string, Conversation | null | undefined>): string {
  return titleOrUntitled(conversations[id]?.title ?? "");
}

/** Where a deleted folder goes, as said on `os` ("the Recycle Bin" on Windows). */
export function trashName(os: HostOs | null): string {
  if (os === "Windows") return wt("trash.windows");
  return os === null ? wt("trash.unknown") : wt("trash.other");
}

/** The Delete dialog's offer to trash the folder: its label and the path, or `null` without a folder. */
export function trashOffer(workspace: Workspace, os: HostOs | null): { label: string; folder: string } | null {
  if (workspace.folder === null || workspace.folder === "") return null;
  return { label: wt("delete.trashFolder", { trash: trashName(os) }), folder: workspace.folder };
}

/** `workspace.delete`'s params: `deleteFolder` is sent only when the person asked for it. */
export function deleteParams(slug: string, trashFolder: boolean): WorkspaceDeleteParams {
  return trashFolder ? { workspace: slug, deleteFolder: true } : { workspace: slug };
}

/** Thrown when the folder to trash is no longer the one the dialog showed: nothing was deleted. */
export class FolderChanged extends Error {
  constructor() {
    super(wt("delete.folderChanged"));
    this.name = "FolderChanged";
  }
}

/**
 * Deletes the workspace shown. The server trashes the folder the workspace has when it runs, and
 * takes no expected folder: when the folder is to go, the workspace is read again just before and
 * the call is refused (`FolderChanged`) if its folder is no longer the one shown.
 */
export async function deleteChecked(
  shown: Workspace,
  trashFolder: boolean,
  read: (slug: string) => Promise<Workspace | null>,
  remove: (params: WorkspaceDeleteParams) => Promise<void>,
): Promise<void> {
  if (trashFolder && (await read(shown.slug))?.folder !== shown.folder) throw new FolderChanged();
  await remove(deleteParams(shown.slug, trashFolder));
}

/**
 * Why `workspace.delete` failed, in words: the running conversations named or the trash's refusal
 * (`-32002`), a plugin change under way (`-32003`), else the server's own message (`explain`).
 */
export function deleteFailure(error: unknown, nameOf: (id: string) => string, explain: Explain, os: HostOs | null = null): string {
  if (error instanceof RpcFailure && error.code === codes.conflict) {
    const refusal = readWorkspaceDeleteRefusal(error.data);
    if (refusal?.reason === "folder") {
      // The sentence ends with its own full stop: one the trash's message brings is dropped.
      const message = withoutTrailingDots(refusal.message.trim());
      return wt("delete.folderRefused", { trash: trashName(os), message });
    }
    if (refusal !== null && refusal.conversations.length > 0) {
      const names = listText(refusal.conversations.map(nameOf));
      return wtCount("delete.running", refusal.conversations.length, { names });
    }
  }
  if (error instanceof FolderChanged) return error.message;
  if (error instanceof RpcFailure && error.code === codes.busy) return wt("delete.busy");
  return explain(error);
}
