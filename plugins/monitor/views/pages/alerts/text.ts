// The sentences about alerts, from the settings and the alert: a tile's footer, a rule as the
// Events card names it, and the culprit's note in the Processes drawer.

import type { ActiveAlert, AlertId, AlertSettings, Proc } from "../../shared/answers.ts";
import type { Formats } from "../../shared/format.ts";
import type { AlertWords } from "./strings.ts";

/** A tile's footer: the alert's bar ("alert above 80% for 2 min"), "alert off", or "" before `alerts` answers. */
export function footer(id: "cpu" | "memory" | "disk", s: AlertSettings | null, f: Formats, w: AlertWords): string {
  if (!s) return "";
  switch (id) {
    case "cpu":
      return s.cpu.on ? w.t("footer.cpu", { percent: f.percent(s.cpu.percent), minutes: w.plural("minutes", s.cpu.minutes) }) : w.t("footerOff");
    case "memory":
      if (!s.memory.on) return w.t("footerOff");
      return s.memory.bytes !== null
        ? w.t("footer.memory", { percent: f.percent(s.memory.percent), size: f.bytes(s.memory.bytes) })
        : w.t("footer.memoryPercent", { percent: f.percent(s.memory.percent) });
    case "disk":
      return s.disk.on ? w.t("footer.disk", { size: f.bytes(s.disk.bytes) }) : w.t("footerOff");
  }
}

/** A rule as an event names it, with its minutes when `long` (a start), without for a clearing. */
export function rule(id: AlertId, s: AlertSettings, long: boolean, f: Formats, w: AlertWords): string {
  switch (id) {
    case "memory":
      return w.t(long ? "rule.memory" : "short.memory", { percent: f.percent(s.memory.percent), minutes: w.plural("minutes", s.memory.minutes) });
    case "cpu":
      return w.t(long ? "rule.cpu" : "short.cpu", { percent: f.percent(s.cpu.percent), minutes: w.plural("minutes", s.cpu.minutes) });
    case "disk":
      return w.t(long ? "rule.disk" : "short.disk", { size: f.bytes(s.disk.bytes) });
    case "process":
      return w.t(long ? "rule.process" : "short.process", { size: f.bytes(s.process.bytes) });
  }
}

/** What the drawer says of a process an alert names: its share, the bar and since when. */
export function culpritNote(a: ActiveAlert, p: Proc | null, papoteRss: number, f: Formats, w: AlertWords): string {
  const rss = p?.rssBytes ?? a.culprit?.rssBytes ?? 0;
  const time = f.time(a.since);
  switch (a.id) {
    case "memory": {
      const total = papoteRss > 0 ? papoteRss : a.value;
      return w.t("culprit.memory", { rss: f.bytes(rss), share: f.percent((rss / Math.max(total, 1)) * 100), total: f.bytes(total), bar: f.bytes(a.bar), time });
    }
    case "cpu":
      return w.t("culprit.cpu", { cpu: f.percent(p?.cpuPercent ?? a.culprit?.cpuPercent ?? 0), bar: f.percent(a.bar), time });
    case "process":
    case "disk":
      return w.t("culprit.process", { rss: f.bytes(rss), bar: f.bytes(a.bar), time });
  }
}
