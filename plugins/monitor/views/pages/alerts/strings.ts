// The words the pages share about alerts (shared/i18n.ts says how a catalogue works): the tiles'
// state and footers, the rules as the Events card names them, the culprit's state and note.

import { catalogue, type Words } from "../../shared/i18n.ts";

const EN = {
  normal: "normal",
  alert: "alert",
  "minutes.one": "{count} min",
  "minutes.other": "{count} min",
  "footer.cpu": "alert above {percent} for {minutes}",
  "footer.memory": "alert at {percent} ({size})",
  "footer.memoryPercent": "alert at {percent}",
  "footer.disk": "alert under {size}",
  footerOff: "alert off",
  "rule.memory": "Memory above {percent} for {minutes}",
  "rule.cpu": "CPU above {percent} for {minutes}",
  "rule.disk": "Free space under {size}",
  "rule.process": "A process above {size}",
  "short.memory": "Memory above {percent}",
  "short.cpu": "CPU above {percent}",
  "short.disk": "Free space under {size}",
  "short.process": "A process above {size}",
  held: "held {duration}",
  "over.memory": "The largest process while memory is over its alert",
  "over.cpu": "The busiest process while CPU is over its alert",
  "over.process": "Over the one-process alert",
  "over.disk": "Over the disk alert",
  overAlert: "over an alert",
  "culprit.memory": "{rss}, {share} of Papote's {total}: the largest of its processes while Papote's memory is over its alert of {bar}, since {time}.",
  "culprit.cpu": "{cpu} CPU now: the busiest of Papote's processes since its CPU went above {bar}; over the alert since {time}.",
  "culprit.process": "{rss}, over the one-process alert of {bar} since {time}.",
  fromAlert: "From the alert at {time}",
} as const;

export type AlertKey = keyof typeof EN;
export type AlertWords = Words<AlertKey>;
export const alertWords: (locale: string) => AlertWords = catalogue<AlertKey>(EN);
