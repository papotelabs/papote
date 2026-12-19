// The Map's words, for its tab and its Dashboard panel, by key with named placeholders, and the
// locale's numbers and plurals (wiki: UI component guidelines › 1. Text: i18n). English only
// until Papote gives plugins catalogues: a locale without its own falls back to `en`.

import { fillerFor, supported } from "@papote/plugin/view";

const EN = {
  title: "Map",
  intro: "Pan and zoom the map; the cross in the middle is where Add place here puts a pin. Pick a place in the list to centre the map on it.",
  mapActions: "Map actions",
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
  attribution: "© OpenStreetMap contributors",
  places: "Places",
  savedIn: "Saved in {file}.",
  colName: "Name",
  colNote: "Note",
  colWhere: "Coordinates",
  colActions: "Actions",
  placeActions: "Actions for {name}",
  edit: "Edit {name}",
  delete: "Delete {name}",
  emptyTitle: "No place yet",
  emptyText: "Move the map to a place, then Add place here. Or ask the Assistant to add one.",
  addTitle: "Add a place",
  editTitle: "Edit {name}",
  fieldName: "Name",
  fieldNote: "Note",
  fieldNoteHint: "Optional.",
  fieldLat: "Latitude",
  fieldLon: "Longitude",
  add: "Add",
  save: "Save",
  cancel: "Cancel",
  formNoName: "Give the place a name.",
  formNameLong: "The name is longer than 80 characters.",
  formNoteLong: "The note is longer than 500 characters.",
  formBadLat: "The latitude is a number from -90 to 90 (48.8566).",
  formBadLon: "The longitude is a number from -180 to 180 (2.3522).",
  deleteTitle: "Delete {name}?",
  deleteText: "The place goes from the map and from {file}.",
  deleteConfirm: "Delete",
  added: "Added {name}.",
  saved: "Saved {name}.",
  deleted: "Deleted {name}.",
  readFailed: "Could not read the places: {reason}",
  changeFailed: "Not saved: {reason}",
  mapFailed: "The map could not be drawn: {reason}",
  unreadable: "the backend answered something else",
  missingPlace: "That place is no longer on the map.",
  panelEmpty: "No place yet: add some in the Map tab.",
  openMap: "Open the map",
  open: "Open {name} on the map",
  "more.one": "and {count} more",
  "more.other": "and {count} more",
} as const;

export type Key = keyof typeof EN;
type Plural = Key extends infer K ? (K extends `${infer B}.other` ? B : never) : never;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
  t(key: Key, vars?: Record<string, string | number>): string;
  /** A plural key (`placesCount`), by `count`, which also fills `{count}`. */
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
}

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const rules = new Intl.PluralRules(loc);
  const fill = fillerFor(loc);
  return {
    locale: loc,
    t: (key, vars) => fill(words[key], vars),
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const text = form in words ? words[form as Key] : words[`${key}.other`];
      return fill(text, { count, ...vars });
    },
  };
}
