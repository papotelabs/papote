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
  liveWide: "{name} at its own width",
  refreshLabel: "Read the mockups again",
  newMockup: "New mockup",
  listingActions: "Mockups actions",
  mockupActions: "{name}: actions",
  moreActions: "More actions",
  "count.one": "{count} mockup",
  "count.other": "{count} mockups",
  folderOpen: "Open the folder {name}",
  edit: "Edit in Files",
  editOf: "Edit in Files: {name}",
  move: "Rename or move",
  moveOf: "Rename or move {name}",
  deleteOf: "Delete {name}",
  deleteTitle: "Delete {name}?",
  deleteAsk: "Its file, {file}, is deleted. Pages and notes that show its block keep their copy; links to it lead nowhere.",
  deleteMockup: "Delete mockup",
  deleted: "{name} deleted",
  created: "Mockup created",
  moved: "Saved",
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
  embedHeading: "Source, ready to paste",
  embedText: "Paste this block into a Wiki page, a note or a reply to show the mockup there. The mockup's source is the text between its first and last lines.",
  embedLabel: "Source of {name}, as a block to paste",
  copyEmbed: "Copy the block",
  copied: "Copied",
  linkText: "Or link to it: {link}",
  liveFailed: "This mockup cannot be drawn live: {reason}",
  name: "Name",
  folder: "Folder",
  folderHint: "Leave empty for the top level, or type a path such as auth/sign-in.",
  kind: "Kind",
  create: "Create mockup",
  cancel: "Cancel",
  save: "Save",
  nameRequired: "Enter a name.",
  nameTooLong: "Enter a name of at most {max} characters.",
  nameTaken: "This folder has a mockup named “{name}”: enter another name.",
  newTitle: "New mockup",
  moveTitle: "Rename or move {name}",
  filter: "Search mockups",
  filterPlaceholder: "Search mockups",
  noMatch: "No mockup matches “{query}”.",
  paneFooter: "{count} in {folder}",
  "kind.ui": "Papote UI",
  "kind.wireframe": "Wireframe",
  "kind.html": "HTML",
  "kindDetail.ui": "Built from Papote's own components, so it can be tried live in this tab.",
  "kindDetail.wireframe": "A quick sketch of boxes, fields and buttons.",
  "kindDetail.html": "A web page in HTML and CSS, shown as a still picture.",
  openInMockups: "Open in Mockups",
  cardUnreadable: "This mockup card cannot be read.",
  // Why a change was not made: in its dialog, or in a toast (views/failures.ts).
  createFailed: "Could not create {name}: {reason}",
  saveFailed: "Could not save {name}: {reason}",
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
