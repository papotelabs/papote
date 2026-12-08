// The Monitor tab's frame (wiki: Monitor plugin › The tab; mockup monitor-plugin, `.mo-head` and
// `.mo-nav`): the header that names the server and the computer, with its addresses, and the
// sub-navigation with the range switch. Built once per locale, then updated in place. The LAN
// address and the public IP each have a copy button (the plugin's `clipboard.write` grant).

import { el, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import { AlertChip } from "./alertChip.ts";
import { RANGES, type Addresses, type Range } from "./shared/answers.ts";
import type { Formats } from "./shared/format.ts";
import { Holder, LiveProp, LiveText, type Drawn } from "./shared/live.ts";
import { PAGE_IDS, type PageId } from "./shared/page.ts";
import type { Snapshot } from "./shared/poller.ts";
import type { SharedWords } from "./shared/strings.ts";

/** Settings › Monitor, at the public IP setting (the shell rings the row a fragment names). */
export const PUBLIC_IP_SETTING = "papote:settings/plugins/monitor#setting-publicIp";

export interface FrameEnv {
  readonly state: Snapshot;
  readonly page: PageId;
  readonly words: SharedWords;
  readonly formats: Formats;
  readonly size: ViewSize;
  /** Now, Unix seconds. */
  readonly now: number;
}

export interface FrameActions {
  selectPage(page: PageId): void;
  selectRange(range: Range): void;
}

const small = (node: LiveText): ElementNode => el("ui-text", { size: "small" }, [node.node]);

/** The words of each page's sub-navigation entry. */
function pageLabel(env: FrameEnv, page: PageId): string {
  const w = env.words;
  if (page === "processes") {
    const n = env.state.processes?.processes.length;
    return n === undefined ? w.t("processesPage") : w.t("processesCount", { count: n });
  }
  return w.t(page === "overview" ? "overview" : page);
}

/** The public IP, by its state: an address, looking up, unavailable, off. */
function publicIpShape(a: Addresses | null): string {
  if (!a) return "none";
  const ip = a.publicIp;
  if (ip.state === "off") return "off";
  if (ip.state === "unavailable") return "unavailable";
  return ip.address ? "on" : "waiting";
}

function publicIpPart(env: FrameEnv): Drawn<FrameEnv> {
  const w = env.words;
  const shape = publicIpShape(env.state.addresses);
  if (shape === "off") {
    const link = el("ui-link", { href: PUBLIC_IP_SETTING }, [w.t("publicIpOff")]);
    const node = el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small" }, [`${w.t("publicIp")} ·`]), link, el("ui-tooltip", { for: link.id, text: w.t("publicIpOffTip") })]);
    return { node, update: () => [] };
  }
  if (shape === "on") {
    const address = new LiveText("");
    const code = el("ui-code", {}, [address.node]);
    const tip = el("ui-tooltip", { for: code.id, text: "" });
    const tipText = new LiveProp(tip, "text");
    const copy = copyButton(w, w.t("copyPublicIp"));
    const node = el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small" }, [w.t("publicIp")]), code, tip, copy.node]);
    const update = (e: FrameEnv) => {
      const ip = e.state.addresses?.publicIp;
      return [
        ...address.set(ip?.address ?? ""),
        ...copy.text.set(ip?.address ?? ""),
        ...tipText.set(ip?.checkedAt ? e.words.t("publicIpTip", { time: e.formats.time(ip.checkedAt) }) : ""),
      ];
    };
    return { node, update };
  }
  if (shape === "unavailable") {
    const last = new LiveText("");
    const node = el("ui-row", { gap: 1, align: "center", wrap: true }, [
      el("ui-text", { size: "small", tone: "warning" }, [`${w.t("publicIp")} · ${w.t("publicIpUnavailable")}`]),
      el("ui-text", { size: "small", emphasis: "low" }, [last.node]),
    ]);
    const update = (e: FrameEnv) => {
      const ip = e.state.addresses?.publicIp;
      const text = ip?.address && ip.lastGoodAt ? e.words.t("publicIpLastGood", { address: ip.address, time: e.formats.when(ip.lastGoodAt, e.now) }) : "";
      return last.set(text);
    };
    return { node, update };
  }
  const node = el("ui-text", { size: "small", emphasis: "low" }, [shape === "waiting" ? `${w.t("publicIp")} · ${w.t("publicIpWaiting")}` : ""]);
  return { node, update: () => [] };
}

function lanPart(env: FrameEnv): Drawn<FrameEnv> {
  const w = env.words;
  if (!env.state.addresses?.lan) {
    return { node: el("ui-text", { size: "small", emphasis: "low" }, [env.state.addresses ? w.t("lanNone") : ""]), update: () => [] };
  }
  const address = new LiveText(env.state.addresses.lan.address);
  const code = el("ui-code", {}, [address.node]);
  const copy = copyButton(w, w.t("copyLan"));
  const node = el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small" }, [w.t("lan")]), code, el("ui-tooltip", { for: code.id, text: w.t("lanTip") }), copy.node]);
  const update = (e: FrameEnv) => {
    const lan = e.state.addresses?.lan?.address ?? "";
    return [...address.set(lan), ...copy.text.set(lan)];
  };
  return { node, update };
}

/** A small copy button for an address (the plugin's `clipboard.write` grant), its text set on update. */
function copyButton(w: SharedWords, label: string): { node: ElementNode<"ui-copy-button">; text: LiveProp<"ui-copy-button", "text"> } {
  const node = el("ui-copy-button", { text: "", label, copiedLabel: w.t("copied"), size: "small" });
  return { node, text: new LiveProp(node, "text") };
}

export class Frame {
  readonly node: ElementNode<"ui-stack">;
  private readonly status = new LiveText("");
  private readonly statusBadge: ElementNode<"ui-badge">;
  private readonly statusTone: LiveProp<"ui-badge", "tone">;
  private readonly version = new LiveText("");
  private readonly pid = new LiveText("");
  private readonly uptime = new LiveText("");
  private readonly count = new LiveText("");
  private readonly machine = new LiveText("");
  private readonly usage = new LiveText("");
  private readonly sampled = new LiveText("");
  private readonly lan = new Holder<FrameEnv>();
  private readonly publicIp = new Holder<FrameEnv>();
  private readonly alertChip: AlertChip;
  private readonly tabs: { page: PageId; label: LiveProp<"ui-tab", "label">; current: LiveProp<"ui-tab", "current"> }[];
  private readonly range: LiveProp<"ui-segmented", "value">;

  constructor(env: FrameEnv, actions: FrameActions, body: ElementNode) {
    const w = env.words;
    this.alertChip = new AlertChip(env.formats.locale);
    this.statusBadge = el("ui-badge", { tone: "neutral" }, [this.status.node]);
    this.statusTone = new LiveProp(this.statusBadge, "tone");
    const facts = el("ui-row", { gap: 3, align: "center", wrap: true }, [
      el("ui-row", { gap: 2, align: "center" }, [this.statusBadge, el("ui-text", { emphasis: "high" }, [w.t("serverName")]), el("ui-text", { size: "small", emphasis: "low" }, [this.version.node])]),
      small(this.pid),
      small(this.uptime),
      small(this.count),
      small(this.machine),
      small(this.usage),
      this.lan.node,
      this.publicIp.node,
      this.alertChip.node,
    ]);
    const head = el("ui-row", { gap: 3, align: "center", justify: "between", wrap: true }, [facts, el("ui-text", { size: "small", emphasis: "low" }, [this.sampled.node])]);
    const tabNodes = PAGE_IDS.map((page) => el("ui-tab", { key: page, label: pageLabel(env, page), current: page === env.page }));
    this.tabs = tabNodes.map((node, i) => ({ page: PAGE_IDS[i] ?? "overview", label: new LiveProp(node, "label"), current: new LiveProp(node, "current") }));
    const strip = el("ui-tabs", { label: w.t("pages") }, tabNodes, {
      select: ({ key }) => { if ((PAGE_IDS as readonly string[]).includes(key)) actions.selectPage(key as PageId); },
    });
    const options = RANGES.map((r) => ({ value: r, label: w.t(`range.${r}`) }));
    const segmented = el("ui-segmented", { value: env.state.range, options, label: w.t("rangeLabel") }, [], {
      change: ({ value }) => { if ((RANGES as readonly string[]).includes(value)) actions.selectRange(value as Range); },
    });
    this.range = new LiveProp(segmented, "value");
    const nav = el("ui-row", { gap: 3, align: "center", justify: "between", wrap: true }, [
      strip,
      el("ui-row", { gap: 2, align: "center" }, [el("ui-text", { size: "small", emphasis: "low" }, [w.t("range")]), segmented]),
    ]);
    this.node = el("ui-stack", { gap: 3, pad: 3 }, [head, nav, body]);
  }

  /** The records that bring the frame up to `env`. */
  update(env: FrameEnv): MutationRecord[] {
    const w = env.words;
    const f = env.formats;
    const p = env.state.processes;
    const sampled = p?.sampledAt ?? null;
    const server = p?.server ?? null;
    const records: MutationRecord[] = [
      ...this.status.set(sampled !== null ? w.t("running") : w.t("notSampled")),
      ...this.statusTone.set(sampled !== null ? "success" : "neutral"),
      ...this.version.set(server?.version ? w.t("version", { version: server.version }) : ""),
      ...this.pid.set(server ? w.t("pid", { pid: String(server.pid) }) : ""),
      ...this.uptime.set(server && sampled !== null && server.startedAt > 0 ? w.t("uptime", { duration: f.duration(sampled - server.startedAt), since: f.when(server.startedAt, env.now) }) : ""),
      ...this.count.set(p ? w.plural("processes", p.processes.length) : ""),
      ...this.machine.set(p && p.machine.cpus > 0 ? w.t("machine", { cores: w.plural("cores", p.machine.cpus), memory: f.bytes(p.machine.memoryBytes) }) : ""),
      ...this.usage.set(p ? w.t("usage", { cpu: f.percent(p.totals.cpuPercent), memory: f.bytes(p.totals.rssBytes) }) : ""),
      ...this.sampled.set(p && sampled !== null ? w.t("sampled", { seconds: p.intervalSeconds, time: f.clock(sampled) }) : ""),
      ...this.lan.show(env.state.addresses?.lan ? "lan" : `none:${String(env.state.addresses !== null)}`, lanPart, env),
      ...this.publicIp.show(publicIpShape(env.state.addresses), publicIpPart, env),
      ...this.alertChip.update({ alerts: env.state.alerts, words: w, formats: f }),
      ...this.range.set(env.state.range),
    ];
    for (const t of this.tabs) records.push(...t.label.set(pageLabel(env, t.page)), ...t.current.set(t.page === env.page));
    return records;
  }
}
