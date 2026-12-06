// Answers of a fake Monitor backend, shaped as plugins/monitor/backend answers them.

import type { Handler } from "./fakeShell.ts";

export const AT = 1_800_000_000;
const GB = 1024 ** 3;
const MB = 1024 ** 2;

/** The computer's other processes, as the backend answers them with `all: true`: rssBytes desc. */
export const OTHERS = [
  { pid: 4100, parentPid: 4, name: "chrome", exe: "C:\\chrome.exe", command: ["chrome.exe", "--type=gpu"], startedAt: AT - 5000, cpuPercent: 3.5, rssBytes: 900 * MB },
  { pid: 5200, parentPid: null, name: "Code", exe: null, command: [], startedAt: AT - 4000, cpuPercent: 1, rssBytes: 400 * MB },
  { pid: 6300, parentPid: 4, name: "svchost", exe: "C:\\Windows\\svchost.exe", command: ["svchost.exe", "-k", "net"], startedAt: AT - 9000, cpuPercent: 0, rssBytes: 30 * MB },
];

export function processesAnswer(range = "10m", all = false): Record<string, unknown> {
  return {
    ...(all ? { others: OTHERS, othersTotal: { cpuPercent: 4.5, rssBytes: 1330 * MB } } : {}),
    sampledAt: AT,
    intervalSeconds: 2,
    range,
    server: { pid: 18244, startedAt: AT - (3 * 86400 + 4 * 3600 + 12 * 60), version: "0.9.0" },
    machine: { cpus: 16, memoryBytes: 32 * GB },
    totals: { processes: 3, cpuPercent: 22.4, rssBytes: 3.8 * GB, byKind: { server: { processes: 1, cpuPercent: 2, rssBytes: 182 * MB } } },
    processes: [
      { pid: 18244, parentPid: null, depth: 0, name: "papote-server", kind: "server", counted: true, cpuPercent: 2, rssBytes: 182 * MB, peakCpuPercent: 3, peakRssBytes: 190 * MB, startedAt: AT - 1000, command: ["papote-server"], exe: null },
      { pid: 17702, parentPid: 18244, depth: 1, name: "rust-analyzer", kind: "lsp", counted: true, cpuPercent: 10, rssBytes: 1.24 * GB, peakCpuPercent: 12, peakRssBytes: 1.3 * GB, startedAt: AT - 900 },
      { pid: 17800, parentPid: 18244, depth: 1, name: "node", kind: "agent", counted: true, cpuPercent: 10, rssBytes: 596 * MB, peakCpuPercent: 11, peakRssBytes: 600 * MB, startedAt: AT - 800, script: "cli.js" },
    ],
  };
}

export function historyAnswer(range = "10m"): Record<string, unknown> {
  const total = [0, 1, 2, 3].map((i) => [AT - 300 + i * 100, 10 + i * 5, (3 + i * 0.25) * GB, 12 + i * 5, (3.1 + i * 0.25) * GB]);
  return { range, columns: ["t", "cpuPercent", "rssBytes", "peakCpuPercent", "peakRssBytes"], total, kinds: { server: total } };
}

export const DISK = {
  measuredAt: AT - 60,
  nextAt: AT + 540,
  tookMs: 120,
  dataFolder: { path: "C:\\data\\app.papote", from: "commandLine", found: true, size: 4.2 * GB, change: 176 * MB },
  logFolder: null,
  changeSince: AT - 86400,
  categories: [{ key: "store", inDataFolder: true, size: 1 * GB, items: 3, change: 0 }],
  workspaces: [],
  inWorkspaces: 6.8 * GB,
  volume: { mount: "C:\\", total: 476 * GB, free: 61.3 * GB },
  largestOver: 250 * MB,
  largest: [],
  unreadable: 0,
};

export const ADDRESSES = { lan: { address: "192.168.1.23", interface: "Ethernet" }, publicIp: { state: "on", address: "203.0.113.42", checkedAt: AT - 600, lastGoodAt: AT - 600 } };

const GiB = 1024 ** 3;

/** `alerts` as the backend answers it (alerting.rs `report`): memory over its bar on rust-analyzer. */
export const ALERTS = {
  settings: {
    notify: true,
    memory: { on: true, percent: 25, minutes: 1, bytes: 8 * GiB },
    cpu: { on: true, percent: 80, minutes: 2 },
    disk: { on: true, freeGb: 20, bytes: 20 * GiB },
    process: { on: false, gb: 4, bytes: 4 * GiB },
  },
  active: [
    { id: "memory", since: AT - 60, overSince: AT - 120, value: 9 * GiB, bar: 8 * GiB, notified: true, culprit: { pid: 17702, startedAt: AT - 3600, name: "rust-analyzer.exe", kind: "lsp", rssBytes: 6 * GiB, cpuPercent: 3 } },
  ],
  events: [
    { id: "cpu", state: "started", at: AT - 7200 },
    { id: "cpu", state: "cleared", at: AT - 6960 },
    { id: "memory", state: "started", at: AT - 60 },
  ],
};

export function backend(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    processes: (args) => processesAnswer(String(args.range ?? "1h"), args.all === true),
    history: (args) => historyAnswer(String(args.range ?? "1h")),
    disk: () => DISK,
    addresses: () => ADDRESSES,
    alerts: () => ALERTS,
    ...overrides,
  };
}
