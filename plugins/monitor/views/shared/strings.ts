// The words every part of the tab shares: the frame (header, sub-navigation, range), the kinds'
// names and the states of a read. A page keeps its own words in its own files (`catalogue` of
// i18n.ts); only words two pages need belong here.

import { catalogue, type Words } from "./i18n.ts";

const EN = {
  // The header.
  serverName: "papote-server",
  running: "running",
  notSampled: "waiting for the first sample",
  version: "v{version}",
  pid: "PID {pid}",
  uptime: "up {duration} · since {since}",
  "processes.one": "{count} process",
  "processes.other": "{count} processes",
  machine: "this computer: {cores} · {memory}",
  "cores.one": "{count} core",
  "cores.other": "{count} cores",
  usage: "CPU {cpu} · memory {memory}",
  lan: "LAN",
  lanNone: "LAN · none",
  lanTip: "This computer's address on its local network, read on the machine: no request",
  publicIp: "public IP",
  publicIpOff: "off",
  publicIpOffTip: "Settings › Monitor › Show the public IP",
  publicIpWaiting: "looking up…",
  publicIpUnavailable: "unavailable",
  publicIpLastGood: "last {address} at {time}",
  publicIpTip: "Asked of api.ipify.org at {time}",
  copyLan: "Copy the LAN address",
  copyPublicIp: "Copy the public IP",
  copied: "Copied",
  alertSince: "{alert} since {time}",
  alertMore: "+{count}",
  sampled: "sampled every {seconds} s · {time}",
  // The sub-navigation and the range.
  pages: "Monitor pages",
  overview: "Overview",
  processesPage: "Processes",
  processesCount: "Processes {count}",
  memory: "Memory",
  disk: "Disk",
  range: "Range",
  rangeLabel: "Time range",
  "range.10m": "10 min",
  "range.1h": "1 h",
  "range.24h": "24 h",
  // The kinds.
  "kind.server": "Server",
  "kind.agent": "Agent session",
  "kind.lsp": "Language server",
  "kind.plugin": "Plugin process",
  "kind.terminal": "Terminal",
  "kind.other": "Other",
  // Who owns a process (shared/owner.ts).
  "owner.untitled": "Untitled conversation",
  "owner.compaction": "Compacting {title}",
  "owner.plugin": "{name} plugin",
  "owner.shell": "shell",
  "owner.terminal": "Terminal · {shell}",
  "owner.terminalIn": "Terminal · {shell} in {folder}",
  "owner.browser": "Browser",
  "owner.papote": "Papote",
  "owner.open": "Open the conversation",
  // Reads.
  loading: "Reading Papote's processes…",
  readFailed: "Monitor's backend did not answer: {message}",
  badShape: "Monitor's backend answered something this tab does not read. Reload the plugin.",
} as const;

export type SharedKey = keyof typeof EN;
export type SharedWords = Words<SharedKey>;

/** The shared words of `locale`. */
export const sharedWords: (locale: string) => SharedWords = catalogue<SharedKey>(EN);
