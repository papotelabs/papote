// The Memory page's words (shared/i18n.ts says how a catalogue works).

import { catalogue, type Words } from "../../shared/i18n.ts";

const EN = {
  byKind: "Memory by kind",
  byKindSub: "resident (RSS), stacked · last {range}",
  chart: "Memory by kind over the last {range}: {now} now, peak {peak} at {time}",
  chartEmpty: "Memory by kind over the last {range}: no sample yet",
  noHistory: "No sample in this range yet.",
  peak: "Peak {value} · {time}",
  scale: "scale 0 to {max}",
  scaleSwitch: "Scale",
  fit: "Fit",
  toAlert: "To the alert",
  alertAt: "The dashed line is the memory alert: {bar} ({percent} of {total}).",
  alertAbove: "The alert is at {bar} ({percent} of {total}), above this scale: To the alert shows it.",
  alertOff: "The memory alert is off.",
  alertTitle: "Memory over its alert",
  alertNow: "Papote's processes hold {value}, above the alert's {bar}, since {time}.",
  alertCulprit: "The largest is {name}, {size}.",
  alertShow: "Show it in Processes",
  page: "Memory by kind and the top consumers",
  legendTip: "{kind}: {size} now. Press to hide it from the chart, again to show it.",
  none: "none",
  allHidden: "Every kind is hidden: press one to show it.",
  "kind.server": "Server",
  "kind.agent": "Agents",
  "kind.lsp": "Language servers",
  "kind.plugin": "Plugins",
  "kind.terminal": "Terminal",
  "kind.other": "Other",
  top: "Top consumers",
  topSub: "now · change in {range}",
  // The table's headers; "Change" also keeps the change column wide enough for "new" (a table
  // cell breaks a word anywhere, and a header never wraps).
  colProcess: "Process",
  colChange: "Change",
  colSize: "Memory",
  topList: "The processes holding the most memory, each opening in Processes",
  itself: "itself",
  notCounted: "{kind} · not counted",
  isNew: "new",
  noChange: "±0",
  "rest.one": "{count} more, under {size}",
  "rest.other": "{count} more, under {size} each",
  noProcesses: "No process sampled yet.",
  computer: "This computer",
  computerValue: "{total} of memory",
  share: "Papote's share",
  shareValue: "{share} of the memory · {rss}",
  shareMeter: "Papote's memory against the computer's: {share}",
} as const;

export type MemoryKey = keyof typeof EN;
export type MemoryWords = Words<MemoryKey>;
export const memoryWords: (locale: string) => MemoryWords = catalogue<MemoryKey>(EN);
