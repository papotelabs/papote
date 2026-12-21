// The Mockups views' words, by key, with named placeholders. English only until Papote gives
// plugins catalogues. Names, paths and the backend's messages are data, shown as they are.

import { fillerFor, supported } from "@papote/plugin/view";
import type { Kind } from "../shared/format.ts";

const EN = {
  loading: "Reading the mockups…",
  loadFailed: "Could not read the mockups: {reason}",
  answerUnreadable: "the Mockups backend answered something this view cannot read",
  retry: "Retry",
  mockupsNotLoaded: "Mockups not loaded",
  mockupNotLoaded: "Mockup not loaded",
  noFolderTitle: "This workspace has no folder",
  noFolderText: "Mockups are kept in the workspace's folder, under .papote/mockups.",
  emptyTitle: "No mockups yet",
  emptyText: "Make one here, or ask the designer agent to propose a screen.",
  mockups: "Mockups",
  allMockups: "All mockups",
  mockupsTree: "Mockups",
  crumbsLabel: "Location",
  crumbsMore: "Earlier folders",
  liveScrolled: "{name}, scrollable",
  refreshLabel: "Read the mockups again",
  newMockup: "New mockup",
  listingActions: "Mockups actions",
  mockupActions: "{name}: actions",
  moreActions: "More actions",
  "count.one": "{count} mockup",
  "count.other": "{count} mockups",
  folderOpen: "Open the folder {name}",
  edit: "Edit",
  openMockup: "Open",
  editOf: "Edit the text of {name} in Files",
  move: "Rename or move",
  moveOf: "Rename or move {name}",
  deleteOf: "Delete {name}",
  deleteAsk: "Delete {name}? Its file, {file}, is deleted too.",
  deleteMockup: "Delete mockup",
  keep: "Keep",
  deleted: "{name} was deleted.",
  created: "{name} was made: {file}.",
  moved: "Saved as {file}.",
  noSuchMockup: "There is no mockup {id}.",
  noSuchFolder: "There is no folder {name}.",
  backToAll: "All mockups",
  mockupFailed: "Could not read {name}: {reason}",
  showAs: "Show as",
  live: "Live",
  picture: "Picture",
  source: "Source",
  liveNote: "Drawn with Papote's own components: fields take typing, buttons do nothing. Elsewhere it is shown as the picture.",
  pictureNote: "As it is shown in a Wiki page, a reply or a note.",
  embedHeading: "Show it in a Wiki page or a note",
  embedText: "Copy this block and paste it into any Markdown document Papote shows:",
  copyEmbed: "Copy the block",
  copied: "Copied",
  linkText: "Or link to it: {link}",
  liveFailed: "This mockup cannot be drawn live: {reason}",
  name: "Name",
  folder: "Folder",
  folderPlaceholder: "Top level; a/b for a subfolder",
  kind: "Kind",
  create: "Make it",
  cancel: "Cancel",
  save: "Save",
  nameRequired: "A mockup needs a name.",
  newTitle: "New mockup",
  moveTitle: "Rename or move {name}",
  filter: "Filter",
  filterPlaceholder: "Find a mockup",
  noMatch: "No mockup matches “{query}”.",
  paneFooter: "{count} in {folder}",
  "kind.ui": "Papote UI",
  "kind.wireframe": "Wireframe",
  "kind.html": "HTML",
  "kindDetail.ui": "Papote's own components, as JSON: drawn live in this tab.",
  "kindDetail.wireframe": "PlantUML Salt: boxes, fields and buttons, quick to sketch.",
  "kindDetail.html": "A page in HTML and CSS. No script runs; nothing is loaded.",
  openInMockups: "Open in Mockups",
  cardUnreadable: "This mockup card cannot be read.",
  // The toasts (views/failures.ts): a write's start once it runs on, and why a change was not made.
  creating: "Making {name}…",
  createFailed: "Could not make {name}: {reason}",
  saving: "Saving {name}…",
  saveFailed: "Could not save {name}: {reason}",
  deleting: "Deleting {name}…",
  deleteFailed: "Could not delete {name}: {reason}",
} as const;

export type Key = keyof typeof EN;

export interface Words {
  locale: string;
  t(key: Key, values?: Readonly<Record<string, string | number>>): string;
  count(n: number): string;
  kind(kind: Kind): string;
  kindDetail(kind: Kind): string;
}

export function words(locale: string): Words {
  const loc = supported(locale);
  const plurals = new Intl.PluralRules(loc);
  const fill = fillerFor(loc);
  const t = (key: Key, values: Readonly<Record<string, string | number>> = {}) => fill(EN[key], values);
  return {
    locale: loc,
    t,
    count: (n) => t(plurals.select(n) === "one" ? "count.one" : "count.other", { count: n }),
    kind: (kind) => t(`kind.${kind}`),
    kindDetail: (kind) => t(`kindDetail.${kind}`),
  };
}
