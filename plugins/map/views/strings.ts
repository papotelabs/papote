// The Map's words, for its tab and its Dashboard panel, by key with named placeholders, and the
// locale's numbers and plurals (wiki: UI component guidelines › 1. Text: i18n). English only
// until Papote gives plugins catalogues: a locale without its own falls back to `en`.

import { catalogue, type Words } from "@papote/plugin/view";

const EN = {
  title: "Map",
  hint: "Drag to move, scroll to zoom, click to add a place or pick a pin.",
  mapActions: "Map actions",
  moreActions: "More",
  zoomIn: "Zoom in",
  zoomOut: "Zoom out",
  panWest: "Move west",
  panNorth: "Move north",
  panSouth: "Move south",
  panEast: "Move east",
  addHere: "Add place here",
  showAll: "Show all places",
  mapLabel: "Map centred on {lat}, {lon}, zoom {zoom}, with {places}",
  "placesCount.one": "{count} place",
  "placesCount.other": "{count} places",
  centre: "Centre {lat}, {lon} · zoom {zoom}",
  mapLicence: "Map licence",
  places: "Places",
  savedIn: "Saved in {file}.",
  colName: "Name",
  colWhere: "Coordinates",
  where: "{lat}, {lon}",
  colActions: "Actions",
  placeActions: "Actions for {name}",
  edit: "Edit {name}",
  delete: "Delete {name}",
  emptyTitle: "No place yet",
  emptyText: "Places are kept in {file}. Click the map where one is to add it, or ask the Assistant.",
  addTitle: "Add a place",
  editTitle: "Edit {name}",
  fieldName: "Name",
  fieldNameHint: "Up to {max} characters.",
  fieldNote: "Note",
  fieldNoteHint: "Optional, up to {max} characters.",
  fieldLat: "Latitude",
  fieldLon: "Longitude",
  add: "Add place",
  save: "Save",
  cancel: "Cancel",
  formNoName: "Give the place a name.",
  formNameLong: "Shorten the name to {max} characters or fewer.",
  formNoteLong: "Shorten the note to {max} characters or fewer.",
  formBadLat: "Enter a latitude from -90 to 90, such as 48.8566.",
  formBadLon: "Enter a longitude from -180 to 180, such as 2.3522.",
  deleteTitle: "Delete {name}?",
  deleteText: "The place {name} goes from the map and from {file}. The other places stay.",
  deleteConfirm: "Delete place",
  added: "Added {name}.",
  saved: "Saved {name}.",
  deleted: "Deleted {name}.",
  readFailed: "Could not read the places: {reason}",
  saveFailed: "Could not save {name}: {reason}",
  notSaved: "{name} was not saved.",
  deleteFailed: "Could not delete {name}: {reason}",
  mapFailed: "The map could not be drawn: {reason}",
  retry: "Retry",
  placesNotLoaded: "Places not loaded",
  saving: "Saving {name}…",
  deleting: "Deleting {name}…",
  unreadable: "the backend answered something else",
  missingPlace: "That place is no longer on the map.",
  panelEmptyText: "Places you add in the Map tab show here.",
  openMap: "Open Map",
  reading: "Reading the places…",
  "more.one": "and {count} more",
  "more.other": "and {count} more",
} as const;

export type Key = keyof typeof EN;

/** The words and formats of one locale: `t`, and `plural` for a plural key (`placesCount`) by `count`, which also fills `{count}`. */
export type Strings = Words<Key>;

/** The Map's words in a locale. */
export const strings = catalogue(EN);
