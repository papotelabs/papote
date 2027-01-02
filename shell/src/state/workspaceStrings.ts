// The words of the workspace menu (Home's cards, the header's switcher), its Rename and Delete
// dialogs, Home's New workspace dialog, and the Settings pages' workspace picker
// (ui/settings/WorkspaceScope.tsx), by key, in one place (the shell has no i18n layer yet: wiki,
// UI component guidelines, "What exists"). Nothing is concatenated; a count picks its plural form
// by the locale's rules (catalog.ts).

import { fill, pluralForm } from "./catalog";

const EN = {
  "menu.label": "Workspace {name}",
  "menu.open": "Open",
  "menu.settings": "Settings",
  "menu.copyLink": "Copy link",
  "menu.rename": "Rename…",
  "menu.delete": "Delete…",
  "copied": "Link to {name} copied",
  "copyFailed": "The link could not be copied: {message}",
  "copyUnavailable": "this window cannot write to the clipboard",
  "rename.title": "Rename workspace",
  "rename.label": "Name",
  "rename.note": "Its address stays /w/{slug}.",
  "rename.save": "Rename",
  "rename.saving": "Renaming…",
  "cancel": "Cancel",
  "name.empty": "Give it a name.",
  "delete.title": "Delete {name}?",
  "delete.body": "Its conversations move to “No workspace”, with their messages. Its folder on this computer is not touched. What its plugins saved for it, such as ended terminals and script approvals, is deleted for good.",
  "delete.bodyTrash": "Its conversations move to “No workspace”, with their messages. Its folder on this computer goes to {trash}, with any working folders (worktrees) inside it. What its plugins saved for it, such as ended terminals and script approvals, is deleted for good.",
  "delete.trashFolder": "Also move its folder to {trash}",
  "delete.folderRefused": "Could not move the folder to {trash}: {message}. The workspace was not deleted.",
  "trash.windows": "the Recycle Bin",
  "trash.other": "the Trash",
  "trash.unknown": "the trash",
  "delete.confirm": "Delete",
  "delete.deleting": "Deleting…",
  "delete.running.one": "It cannot be deleted while {count} of its conversations is working or waiting for you: {names}. Stop or answer it first.",
  "delete.running.other": "It cannot be deleted while {count} of its conversations are working or waiting for you: {names}. Stop or answer them first.",
  "delete.folderChanged": "The workspace's folder changed since this dialog opened. Nothing was deleted: close this and check the folder first.",
  "delete.busy": "A plugin is being added or removed there. Try again once it is done.",
  "new.button": "New workspace",
  "new.title": "New workspace",
  "new.name": "Name",
  "new.namePlaceholder": "For example: Garden",
  "new.folder": "Folder (optional)",
  "new.folderPlaceholder": "Full path of a folder, or use Browse…",
  "new.folderHint": "An existing folder on this computer, as a full path. Plugins that use the workspace folder need one; you can set it later in its settings.",
  "new.create": "Create",
  "new.creating": "Creating…",
  "card.plugins": "Plugins",
  "card.noPlugins": "No plugins yet: talk to the Assistant in it.",
  "card.more.one": "+{count} more plugin",
  "card.more.other": "+{count} more plugins",
  "card.moreLabel": "and {names}",
  "switcher.label": "Switch workspace",
  "switcher.openCurrent": "Opens this workspace",
  "switcher.openHome": "Opens the list of workspaces",
  "switcher.home": "Home",
  "switcher.heading": "Workspaces",
  "switcher.loading": "Loading…",
  "home.loading": "Loading your workspaces…",
  "switcher.none": "No workspace yet.",
  "scope.settings.lead": "in",
  "scope.settings.label": "in {name}. Show another workspace's settings",
  "scope.settings.heading": "Settings of",
  "scope.plugins.lead": "Plugins of",
  "scope.plugins.label": "Plugins of {name}. List another workspace's plugins",
  "scope.plugins.heading": "Plugins of",
  "scope.caps.one": "{count} step · {cost} per turn",
  "scope.caps.other": "{count} steps · {cost} per turn",
  "scope.capsSteps.one": "{count} step per turn",
  "scope.capsSteps.other": "{count} steps per turn",
  "scope.capsCost": "{cost} per turn",
  "scope.capsNone": "No per-turn cap",
  "scope.loading": "Loading…",
  "scope.failed": "The workspaces could not be listed: {message}",
  "scope.none": "No workspace yet.",
} as const;

export type WorkspaceStringKey = keyof typeof EN;
type Plural<K extends string> = K extends `${infer P}.one` ? P : never;
export type WorkspacePluralKey = Plural<WorkspaceStringKey>;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function wt(key: WorkspaceStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** `key`'s sentence for `count`, in the plural form the locale's rules pick. */
export function wtCount(key: WorkspacePluralKey, count: number, values: Record<string, string | number> = {}): string {
  return wt(`${key}.${pluralForm(count)}`, { ...values, count });
}
