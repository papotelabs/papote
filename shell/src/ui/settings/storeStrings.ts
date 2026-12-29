// The words of a plugin's store page and of the install view's shared parts (StorePage.tsx,
// StoreCrumbs.tsx, StoreSections.tsx, StoreDetails.tsx, SourceInstallParts.tsx), as the other
// `*Strings.ts`: the shell's English catalogue for them, values put in by name, numbers in the
// locale, plurals by the locale's rules (state/catalog.ts). A placeholder an element is drawn at
// (`{publisher}`, `{file}`) is left for RichText (WithPart.tsx). What a plugin.json says is shown
// as it is.

import { catalogue } from "../../state/catalog";

const EN = {
  // The way back and the breadcrumb
  "crumbs.label": "Breadcrumb",
  "crumbs.settings": "Settings",
  "crumbs.marketplace": "Marketplace",
  "crumbs.added": "This workspace's plugins",
  "back.marketplace": "Back to the Marketplace",
  "back.added": "Back to this workspace's plugins",
  // The page
  loading: "Loading the plugin…",
  "notFound.title": "No plugin “{plugin}”",
  "notFound.text": "No plugin with this id was found in the plugin folder when Papote started.",
  "refused.lead": "Its plugin.json was refused, so it is not loaded.",
  failed: "This plugin could not be shown: {message}",
  retry: "Try again",
  legend: "What {name} says about itself, needs, adds and asks for comes from its {file}.",
  // The header
  by: "by {publisher}",
  version: "v{version}",
  open: "Open",
  "open.label": "Open {name}",
  settings: "Settings",
  "settings.label": "Settings of {name} in {workspace}",
  "state.unknown": "State unknown in {workspace}",
  "state.added": "✓ Added",
  "state.failedIn": "failed in {workspace}",
  "state.addedTo": "{added} to {workspace}",
  "state.since": "since {date}",
  "state.notAdded": "Not added to {workspace}",
  // About
  "about.title": "About",
  "about.none": "No description.",
  "shots.title": "Screenshots",
  "shots.missing": "Screenshot not available",
  "shots.missingLabel": "Screenshot not available: {caption}",
  "shots.loading": "Loading the screenshot",
  keywords: "Keywords",
  "keyword.search": "Search the Marketplace for {keyword}",
  // Dependencies
  "deps.title": "Dependencies",
  "deps.note": "checked against the plugins found in this Papote and added to {workspace}",
  "deps.requires": "Requires",
  "dep.added": "✓ added",
  "dep.mismatch": "wrong version",
  "dep.missing": "not found",
  "dep.wouldAdd": "would be added",
  "deps.requiredBy": "Required by",
  "deps.requiredByNote": "plugins found here",
  "dep.requiresThis": "requires {plugin} {range}",
  "dep.view": "View",
  "dep.viewLabel": "View {name}",
  "deps.ordering": "Order and conflicts",
  "order.priority": "priority {priority}",
  "order.before": "before {plugins}",
  "order.after": "after {plugins}",
  "order.conflicts": "conflicts with {plugins}",
  "deps.programs": "Programs it needs",
  "program.always": "Needed in every workspace. A program on this computer, not a plugin.",
  "program.optional": "Used when the workspace uses it. A program on this computer, not a plugin.",
  "program.required": "required",
  "program.optionalTag": "optional",
  // What it adds
  "adds.title": "What it adds",
  "adds.more": "+{count} more",
  // Permissions
  "perms.title": "Permissions",
  "perms.none": "None: it reads no file, runs no program and reaches no address.",
  "perms.lead": "Granted when it is added.",
  // Details
  "details.title": "Details",
  "details.version": "Version",
  "details.api": "plugin API {api}",
  "details.replaces": "replaces {version}",
  "details.whatsNew": "What's new in {version}",
  "details.links": "Links",
  "details.homepage": "Homepage",
  "details.repository": "Repository",
  "details.support": "Support",
  "details.license": "License",
  "details.source": "Source",
  "details.unsigned": "unsigned",
  "details.id": "Id",
  "details.localNote": "Read from the local folder this Papote was started with; local folders are not signed, so it grants only the local origin.",
  "warn.title": "Dropped from its plugin.json",
  "warn.note": "The plugin still loads; these fields are left out of this page.",
} as const;

export type StoreKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, with `{name}` put in from `values`. */
export const mp = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const mpCount = words.count;
