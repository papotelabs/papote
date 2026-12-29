// The words of installing a plugin from a folder or a zip (InstallPage, InstallPicker, InstallView,
// InstallSections, InstallConfirmDialog, FolderChoiceDialog) and of uninstalling one (UninstallButton), as the other `*Strings.ts`: the
// shell's English catalogue for them, values put in by name, numbers in the locale, plurals by the
// locale's rules (state/catalog.ts). Names, versions and paths are shown as they are.

import { catalogue } from "../../state/catalog";

const EN = {
  cancel: "Cancel",
  // How to use a folder (FolderChoiceDialog.tsx)
  "folder.title": "Use this folder how?",
  "folder.copy": "Install a copy",
  "folder.copy.detail": "A snapshot, into Papote's plugins folder. Later edits to the folder change nothing until you install again.",
  "folder.develop": "Use this folder while I develop it",
  "folder.develop.detail": "Adds the folder as a Local folder source and runs the plugin from there, with Reload.",
  "folder.continue": "Continue",
  // The install page (InstallPage.tsx)
  "page.crumbs": "Breadcrumb",
  "page.settings": "Settings",
  "page.marketplace": "Marketplace",
  "page.here": "Install from a file",
  "page.reading": "Reading {path}…",
  "page.readFailed": "The {picked} could not be read: {message}",
  "page.nothingInstalled": "Nothing was installed.",
  "page.back": "‹ Back to Marketplace",
  "page.another": "Choose another folder or zip…",
  "page.noneTitle": "Nothing to install",
  "page.noneBody": "Pick a plugin folder or a .zip: Papote reads it and shows what installing it would do.",
  // Picking a folder or a zip (InstallPicker.tsx)
  "pick.button": "Install from folder or zip…",
  "pick.menu": "Install from",
  "pick.folder": "Folder…",
  "pick.zip": "Zip…",
  "pick.folderTitle": "Choose a plugin folder",
  "pick.zipTitle": "Choose a plugin zip",
  "pick.zipFilter": "Plugin zip",
  "pick.dialogTitle": "Install from a folder or a zip",
  "pick.choose": "Choose",
  "pick.notFound": "There is no folder or .zip file at this path. A plugin folder has a plugin.json file at its root.",
  "pick.failed": "The file dialog could not open: {message}",
  // The install view (InstallView.tsx)
  "view.by": "by {publisher}",
  "view.claimsBy": "says it is by {publisher} · not verified",
  "view.fromFile": "From a file",
  "view.fromFileTitle": "Installed from a file, unsigned: no source or publisher vouches for it",
  "view.version": "v{version}",
  "view.api": "plugin API {api}",
  "view.notInstalled": "Not installed",
  "view.installed": "{version} installed",
  "view.fromZip": "From the zip {path}",
  // The install view's sections (InstallSections.tsx)
  "perm.title": "Permissions",
  "perm.note": "· from its plugin.json",
  "perm.none": "None: it reads no file, runs no program and reaches no address.",
  "perm.lead": "Asked when you add it to a workspace; where it is added already, what is new is asked after the install.",
  "perm.newIn": "new in {version}",
  "perm.removed": "No longer asked for",
  "perm.addedItems": "as its plugin.json writes them: {items}",
  "perm.removedItems": "As its plugin.json wrote them: {items}",
  "powers.title": "Also new in {version}",
  "powers.note": "· beyond its permissions",
  "powers.agents": "Lends new agents to your workspaces ({agents}).",
  "powers.note.changed": "Changes the note it puts in every agent's instructions.",
  "powers.confirm": "No longer asks before every call of {tools}.",
  "powers.slots": "Takes part in other plugins' calls: {slots}.",
  "powers.sensitive": "No longer marks these settings sensitive, so a value from a cloned repository applies without asking: {settings}.",
  "powers.acting": "These views now act for you with the core: {views}.",
  "powers.links": "Opens new kinds of links: {schemes}.",
  "powers.fences": "Draws new kinds of code blocks: {langs}.",
  "powers.globalKeys": "Its keys work even while Papote is not in front: {commands}.",
  "powers.ui": "Changes more of Papote's own interface: {changes}.",
  "problems.lead": "It cannot be installed:",
  "notes.shadowed": "A local folder's plugin with this id is running: it keeps running instead of the installed copy until it is gone from the local folder.",
  "notes.conflicts": "It conflicts with {plugins}: both can be installed, but not added to the same workspace.",
  "details.title": "Details",
  "details.version": "Version",
  "details.replaces": " · replaces {version}",
  "details.api": " · plugin API {api}",
  "details.origin": "Origin",
  "details.picked": "Picked",
  "details.readAt": "· read at {time}",
  "details.signature": "Signature",
  "details.unsigned": "Not signed",
  "details.unsignedNote": "· no key, so no publisher badge",
  "details.updates": "Updates",
  "details.updatesNone": "None on its own: no source offers this copy. Install a newer file to update it.",
  "details.license": "License",
  "details.source": "Everything on this page comes from the package's plugin.json.",
  // The install confirmation (InstallConfirmDialog.tsx)
  "confirm.new": "Install {name} {version}?",
  "confirm.update": "Update {name} to {version}?",
  "confirm.reinstall": "Reinstall {name} {version}?",
  "confirm.downgrade": "Downgrade {name} to {version}?",
  "confirm.unsigned": "No publisher vouches for this plugin: it was not signed.",
  "confirm.copyZip": "Papote copies the zip's plugin into its plugins folder, with the {badge} badge. No source updates it: install a newer file to update it.",
  "confirm.copyFolder": "Papote copies the folder into its plugins folder, as it is now, with the {badge} badge. No source updates it: install a newer file to update it.",
  "confirm.kept": "{version} is kept: Undo puts it back, until the next update.",
  "confirm.older": "{version} is older than {replaces}: what {replaces} added may not work with it.",
  "confirm.restarts": "Where it is added, it restarts with this version; anything it asks for beyond the grant there is asked next. If it comes from another folder, file or source than the copy you added, it stops there until you remove it and add it again.",
  "confirm.shadowed": "A local folder's plugin with this id keeps running instead, until it is gone.",
  "view.fromFolder": "A copy of the folder {path} · later edits to the folder change nothing until you install again",
  // Uninstall… on a store page (UninstallButton.tsx)
  "uninstall.button": "Uninstall…",
  "uninstall.blocked": "To uninstall it, remove it from {workspaces} first.",
  "uninstall.title": "Uninstall {name}?",
  "uninstall.text": "Every version of {name} in Papote's plugins folder is removed: {version}, and the one kept for Undo if any. To get it back, install its folder or zip again.",
  "uninstall.confirm": "Uninstall",
  "uninstall.done": "{name} was uninstalled.",
  "uninstall.doneLeft": "{name} was uninstalled. Some files are removed at the next start.",
} as const;

export type InstallKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, with `{name}` put in from `values`. */
export const ins = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const insCount = words.count;
/** The text of `key` cut around `{slot}`, for an element drawn there. */
export const insAround = words.around;
