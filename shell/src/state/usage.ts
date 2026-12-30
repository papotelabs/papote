// A plugin's Usage section (wiki: Plugin sandbox › Usage counts): `activity.usage` for one plugin
// in one workspace over 24 h, 7 days or all kept, turned into the tiles the store page draws.
// Pure but for the call, so the tiles are tested without a page.

import type { PluginUsage } from "@bindings/PluginUsage";
import type { Tally } from "@bindings/Tally";
import type { UsageWindow } from "@bindings/UsageWindow";
import { sizeText } from "@papote/plugin";
import { connection } from "./client";
import { pl, type PluginLifeKey } from "./pluginLifeStrings";

export const USAGE_WINDOWS: readonly UsageWindow[] = ["24h", "7d", "all"];

/** The plugin's totals in the window; zeros when it has no entry there. */
export async function loadUsage(workspace: string, plugin: string, window: UsageWindow): Promise<PluginUsage> {
  const result = await connection.request("activity.usage", { workspace, plugin, window });
  return result.plugins.find((p) => p.plugin === plugin) ?? emptyUsage(plugin);
}

const ZERO: Tally = { count: 0, bytes: 0 };

export function emptyUsage(plugin: string): PluginUsage {
  return { plugin, network: ZERO, proxy: ZERO, programs: ZERO, secrets: ZERO, files: ZERO, refusals: ZERO, failures: ZERO };
}

/** A size in the locale's units: `0 B`, `12 KB`, `2.1 MB` (powers of 1024, at most one decimal). */
export function formatBytes(bytes: number, locale?: string): string {
  const units = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"] as const;
  let value = Math.max(0, bytes);
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return sizeText(new Intl.NumberFormat(locale, {
    style: "unit",
    unit: units[unit],
    unitDisplay: "short",
    maximumFractionDigits: unit === 0 || value >= 10 ? 0 : 1,
  }), value);
}

export interface UsageTile {
  key: keyof Omit<PluginUsage, "plugin">;
  label: string;
  icon: string;
  count: number;
  /** The bytes line, or a muted word when none were counted. */
  bytes: string;
  /** Refusals and failures, when any: drawn on the error colour. */
  bad: boolean;
}

const TILES: readonly { key: UsageTile["key"]; label: PluginLifeKey; icon: string; bad: boolean }[] = [
  { key: "network", label: "use.network", icon: "globe", bad: false },
  { key: "proxy", label: "use.proxy", icon: "globe", bad: false },
  { key: "programs", label: "use.programs", icon: "square-terminal", bad: false },
  { key: "secrets", label: "use.secrets", icon: "key", bad: false },
  { key: "files", label: "use.files", icon: "file", bad: false },
  { key: "refusals", label: "use.refusals", icon: "circle-alert", bad: true },
  { key: "failures", label: "use.failures", icon: "triangle-alert", bad: true },
];

/** The tiles, in the mockup's order, the proxy and failures after it as the wiki adds them. */
export function usageTiles(usage: PluginUsage, locale?: string): UsageTile[] {
  return TILES.map((t) => {
    const tally = usage[t.key];
    return {
      key: t.key,
      label: pl(t.label),
      icon: t.icon,
      count: tally.count,
      bytes: tally.bytes > 0 ? formatBytes(tally.bytes, locale) : pl("use.noBytes"),
      bad: t.bad && tally.count > 0,
    };
  });
}

/** Whether anything was counted at all. */
export function anyUsage(usage: PluginUsage): boolean {
  return TILES.some((t) => usage[t.key].count > 0);
}
