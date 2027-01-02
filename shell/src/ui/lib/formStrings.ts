// The forms family's own words, used when a view gives none (the shell has no i18n layer; each
// area keeps a catalogue of English strings: wiki, UI component guidelines, rule 1).

export const FORM_EN = {
  filter: "Filter",
  noMatch: "Nothing matches",
  count: "{count} chosen",
  options: "Options of {field}",
  showOptions: "Show options",
  tagPlaceholder: "Add…",
  removeTag: "Remove {tag}",
  keyName: "Name",
  keyValue: "Value",
  add: "Add",
  remove: "Remove {name}",
  removeUnnamed: "Remove this row",
  low: "Minimum",
  high: "Maximum",
  none: "Nothing chosen",
  /** A long icon picker's search field. */
  searchIcons: "Search icons",
  /** How many icons a long icon picker shows. */
  iconCount: "{count} icons",
  iconCountOne: "1 icon",
  /** A control's name with what it holds: a picker's choice, a range slider's thumb. */
  named: "{label}: {value}",
  /** A range slider's reading, low to high. */
  range: "{low} – {high}",
} as const;
