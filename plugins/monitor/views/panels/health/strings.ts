// The words of Monitor's Dashboard panels (health, cpu, memory, disk, alerts; mockup
// monitor-plugin#dashboard); their titles are in plugin.json. English only until
// Papote gives plugins catalogues (shared/i18n.ts); numbers and sizes come in already formatted.

import { catalogue, type Words } from "../../shared/i18n.ts";

const EN = {
  cpu: "CPU",
  memory: "Memory",
  disk: "Disk",
  "cores.one": "of {count} core",
  "cores.other": "of {count} cores",
  memorySub: "{share} of {total}",
  diskFigure: "{free} free",
  diskSub: "data {size}",
  diskMeasuring: "measuring…",
  top: "top: {name}",
  waiting: "…",
  cpuChart: "Papote's CPU over the last {range}",
  memoryChart: "Papote's memory over the last {range}",
  diskBar: "The data folder's drive: {free} free of {total}",
  allNormal: "All normal",
  normalWith: "{normal} · {processes}",
  "processes.one": "{count} process",
  "processes.other": "{count} processes",
  openMonitor: "Open Monitor",
  alertIcon: "Alert",
  showIt: "Show it",
  // The alert line: the alert, how long it has held, and its culprit.
  memoryOver: "Memory over {percent}",
  cpuOver: "CPU over {percent}",
  processOver: "One process over {size}",
  diskUnder: "Disk under {size} free",
  alertRest: "for {duration} · {who}.",
  alertRestAlone: "for {duration}.",
  culpritSize: "{name} {size}",
  culpritCpu: "{name} {percent}",
  diskNow: "{size} free",
  loading: "Reading…",
  readFailed: "Could not read Monitor: {message}",
  badShape: "Monitor answered something this panel does not read.",
} as const;

export type HealthKey = keyof typeof EN;
export type HealthWords = Words<HealthKey>;

export const healthWords: (locale: string) => HealthWords = catalogue<HealthKey>(EN);
