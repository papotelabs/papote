// The right-click menu of a workspace, on Home's cards and in the header (the switcher's button
// when it shows a workspace, and each row of its list): Open, Settings, Copy link, Rename…,
// Delete…. Opened as the conversation rows' menu is (ui/dock/RowMenu.tsx): at the pointer, or
// below the focused item for the Menu key and Shift+F10; Escape or a press outside closes it and
// focus goes back to the item. Its state is state/workspaceMenu.ts; its dialogs
// WorkspaceDialogs.tsx. No `shell.menu` items from plugins here yet: the place has no slot name
// (wiki: Slot gaps, row 19, as the conversation rows').

import type { Workspace } from "@bindings/Workspace";
import { Show, createEffect, createMemo, untrack } from "solid-js";
import { workspaces } from "../../state/client";
import { framedWorkspace, navigate, settingsHref, workspaceHref } from "../../state/router";
import { workspaceReturnHref } from "../../state/placeMemory";
import { DEFAULT_PAGE } from "../../state/settingsCategories";
import { toasts } from "../../state/toasts";
import { createWorkspaceMenuModel, workspaceLink, type Focusable } from "../../state/workspaceMenu";
import { wt } from "../../state/workspaceStrings";
import { Menu, MenuDivider, MenuItem } from "../lib";
import { menuTriggers } from "../lib/contextMenu";
import { DeleteWorkspaceDialog, RenameWorkspaceDialog } from "./WorkspaceDialogs";
import { clearRenameDraft, renameDraftOf } from "./renameDraft";

/** The toasts' owner: Copy link's own. */
const OWNER = {};

/** Puts the workspace's whole address on the clipboard and says so in a toast. */
async function copyLink(slug: string, name: string): Promise<void> {
  const from = wt("menu.label", { name });
  try {
    const clipboard = typeof navigator === "undefined" ? undefined : navigator.clipboard;
    if (clipboard === undefined) throw new Error(wt("copyUnavailable"));
    await clipboard.writeText(workspaceLink(window.location.origin, workspaceHref(slug)));
    toasts.pushView(OWNER, "copy-link", from, { text: wt("copied", { name }), tone: "success" }, null);
  } catch (error) {
    const message = error instanceof Error ? error.message : wt("copyUnavailable");
    toasts.pushView(OWNER, "copy-link", from, { text: wt("copyFailed", { message }), tone: "danger", cause: message }, null);
  }
}

/**
 * One place's menu. `id` names its panel (one per place). `hrefOf` is where Open goes, as a click
 * on the item does. `fallback` takes focus when the item it opened on is gone; `onLeave` runs
 * before Open or Settings navigates (the switcher closes).
 */
export function createWorkspaceMenu(options: {
  id: string;
  hrefOf?: (slug: string) => string;
  fallback?: () => Focusable | undefined;
  onLeave?: () => void;
}) {
  const model = createWorkspaceMenuModel<HTMLElement>(options.fallback);
  // The record stays once it leaves the list (deleted here or elsewhere), so the dialog about it
  // stays mounted until it closes.
  const workspace = createMemo<Workspace | undefined>((prev) => {
    const t = model.target();
    if (t === null) return undefined;
    return workspaces.list.find((w) => w.slug === t.slug) ?? (prev?.slug === t.slug ? prev : undefined);
  });
  // A Rename left open with a name typed opens again, once the list says the workspace still exists.
  let restoring = renameDraftOf(options.id) !== null;
  createEffect(() => {
    if (!restoring || workspaces.status !== "ready") return;
    restoring = false;
    const kept = renameDraftOf(options.id);
    if (kept === null) return;
    if (!workspaces.list.some((w) => w.slug === kept.slug)) {
      clearRenameDraft(options.id);
      return;
    }
    untrack(() => {
      model.open({ slug: kept.slug, at: { x: 0, y: 0 }, from: document.body });
      model.show("rename");
    });
  });
  const go = (href: string) => {
    options.onLeave?.();
    navigate(href);
  };
  /** Opens the menu on `slug`, at `at`, from the item `from`. */
  const open = (slug: string, at: { x: number; y: number }, from: HTMLElement) => { model.open({ slug, at, from }); };
  /** The item's handlers: a right-click, the Menu key or Shift+F10 opens the menu on `slug`. */
  const triggers = (slug: string) => menuTriggers<HTMLElement>((at, from) => {
    open(slug, at, from);
    return true;
  });

  const view = (
    <Show when={workspace()}>
      {(ws) => (
        <>
          <Menu
            open={model.view() === "menu"}
            near={model.target()?.from}
            at={model.target()?.at}
            label={wt("menu.label", { name: ws().name })}
            id={options.id}
            data-workspace={ws().slug}
            onClose={() => { model.menuClosed(); }}
          >
            <MenuItem icon="arrow-right" label={wt("menu.open")} data-action="open" onSelect={() => { go((options.hrefOf ?? workspaceReturnHref)(ws().slug)); }} />
            <MenuItem icon="settings" label={wt("menu.settings")} data-action="settings" onSelect={() => { go(settingsHref(DEFAULT_PAGE, ws().slug)); }} />
            <MenuItem icon="link" label={wt("menu.copyLink")} data-action="copy-link" onSelect={() => void copyLink(ws().slug, ws().name)} />
            <MenuDivider />
            <MenuItem icon="pencil" label={wt("menu.rename")} data-action="rename" aria-haspopup="dialog" onSelect={() => { model.show("rename"); }} />
            <MenuItem icon="trash-2" label={wt("menu.delete")} danger data-action="delete" aria-haspopup="dialog" onSelect={() => { model.show("delete"); }} />
          </Menu>
          <RenameWorkspaceDialog open={model.view() === "rename"} workspace={ws()} menu={options.id} onClose={() => { model.close(); }} />
          <DeleteWorkspaceDialog
            open={model.view() === "delete"}
            workspace={ws()}
            onClose={() => { model.close(); }}
            onDeleted={() => {
              const wasOpen = framedWorkspace() === ws().slug;
              model.close();
              if (wasOpen) go("/");
            }}
          />
        </>
      )}
    </Show>
  );
  return { open, triggers, view };
}
