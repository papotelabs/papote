// The Monitor tab's frame (wiki: Monitor plugin › The tab; mockup monitor-plugin, `.mo-head` and
// `.mo-nav`): the `ui-page-header` that names the server and the computer, with its addresses as
// facts and the range switch in its toolbar, then the pages' tabs. Built once per locale, then
// updated in place. The facts are few, to stay on two lines in a narrow tab: what a page repeats
// (the number of processes, the computer's size, the start, the sampling period) is left out or
// in a tooltip. The LAN address and the public IP each have a copy button (the plugin's
// `clipboard.write` grant); the public IP is drawn as dots until its Show button is pressed.

import { el, send, setProp, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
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

/**
 * A fact with a tooltip for what it leaves out. The tooltip hangs on a row: the shell finds no
 * `ui-text` to hang it on. Nothing in the header can take the focus without looking like an
 * action, so what a tooltip says that the pages do not (the start, the sampling period) is said
 * again in the frame's quiet line under the page (`about`), where the keyboard and the eye read it.
 */
class Fact {
  readonly node: ElementNode;
  private readonly text = new LiveText("");
  private readonly tip: LiveProp<"ui-tooltip", "text">;

  constructor() {
    const box = el("ui-row", { gap: 0 }, [small(this.text)]);
    const tip = el("ui-tooltip", { for: box.id, text: "" });
    this.tip = new LiveProp(tip, "text");
    this.node = el("ui-row", { gap: 0 }, [box, tip]);
  }

  set(text: string, tip: string): MutationRecord[] {
    return [...this.text.set(text), ...this.tip.set(tip)];
  }
}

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

/**
 * What masks the public IP until asked: `draw(e, shown)` gives a part's records, `eye` is its
 * Show / Hide button. Hidden when built, so at each mount of the tab: the address is in no
 * screenshot unless asked for. A press redraws in place, so the focus stays on the button.
 */
function masked(env: FrameEnv, reveal: Reveal, draw: (e: FrameEnv, shown: boolean) => MutationRecord[]): { eye: ElementNode<"ui-icon-button">; update(e: FrameEnv): MutationRecord[] } {
  const w = env.words;
  let last = env;
  reveal.shown = false;
  const eye = el("ui-icon-button", { icon: "eye", label: w.t("showPublicIp"), size: "small" }, [], {
    press: () => {
      const shown = !reveal.shown;
      reveal.shown = shown;
      send(setProp(eye, "icon", shown ? "eye-off" : "eye"), setProp(eye, "label", w.t(shown ? "hidePublicIp" : "showPublicIp")), ...draw(last, shown));
    },
  });
  return { eye, update: (e) => { last = e; return draw(e, reveal.shown); } };
}

/** Whether the public IP is shown now: the frame's, read when the tab is hidden. */
interface Reveal {
  shown: boolean;
}

function publicIpPart(env: FrameEnv, reveal: Reveal): Drawn<FrameEnv> {
  const w = env.words;
  const shape = publicIpShape(env.state.addresses);
  if (shape === "off") {
    const link = el("ui-link", { href: PUBLIC_IP_SETTING }, [w.t("publicIpOff")]);
    const node = el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small" }, [`${w.t("publicIp")} ·`]), link, el("ui-tooltip", { for: link.id, text: w.t("publicIpOffTip") })]);
    return { node, update: () => [] };
  }
  if (shape === "on") {
    const address = new LiveText(w.t("publicIpMasked"));
    const box = el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small" }, [w.t("publicIp")]), el("ui-code", {}, [address.node])]);
    const tip = el("ui-tooltip", { for: box.id, text: "" });
    const tipText = new LiveProp(tip, "text");
    const copy = copyButton(w, w.t("copyPublicIp"));
    // Copy works while masked: the button's `text` is what a press copies, and the shell draws none of it.
    const mask = masked(env, reveal, (e, shown) => {
      const ip = e.state.addresses?.publicIp;
      return [
        ...address.set(shown ? ip?.address ?? "" : e.words.t("publicIpMasked")),
        ...copy.text.set(ip?.address ?? ""),
        ...tipText.set(ip?.checkedAt ? e.words.t("publicIpTip", { time: e.formats.time(ip.checkedAt) }) : ""),
      ];
    });
    return { node: el("ui-row", { gap: 1, align: "center" }, [box, tip, mask.eye, copy.node]), update: mask.update };
  }
  if (shape === "unavailable") {
    const last = new LiveText("");
    // The last good address is masked as the address is; with none, there is nothing to show.
    const known = (e: FrameEnv) => {
      const ip = e.state.addresses?.publicIp;
      return ip?.address && ip.lastGoodAt ? { address: ip.address, at: ip.lastGoodAt } : null;
    };
    const mask = masked(env, reveal, (e, shown) => {
      const k = known(e);
      return last.set(k ? e.words.t("publicIpLastGood", { address: shown ? k.address : e.words.t("publicIpMasked"), time: e.formats.when(k.at, e.now) }) : "");
    });
    const noLast = new LiveProp(mask.eye, "disabled");
    const node = el("ui-row", { gap: 1, align: "center", wrap: true }, [
      el("ui-text", { size: "small", tone: "warning" }, [`${w.t("publicIp")} · ${w.t("publicIpUnavailable")}`]),
      el("ui-text", { size: "small", emphasis: "low" }, [last.node]),
      mask.eye,
    ]);
    return { node, update: (e) => [...mask.update(e), ...noLast.set(known(e) === null)] };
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
  const box = el("ui-row", { gap: 1, align: "center" }, [el("ui-text", { size: "small" }, [w.t("lan")]), el("ui-code", {}, [address.node])]);
  const copy = copyButton(w, w.t("copyLan"));
  const node = el("ui-row", { gap: 1, align: "center" }, [box, el("ui-tooltip", { for: box.id, text: w.t("lanTip") }), copy.node]);
  const update = (e: FrameEnv) => {
    const lan = e.state.addresses?.lan?.address ?? "";
    return [...address.set(lan), ...copy.text.set(lan)];
  };
  return { node, update };
}

/** A small copy button for an address (the plugin's `clipboard.write` grant): an icon alone, `name` its accessible name; its text is set on update. */
function copyButton(w: SharedWords, name: string): { node: ElementNode<"ui-copy-button">; text: LiveProp<"ui-copy-button", "text"> } {
  const node = el("ui-copy-button", { text: "", copyLabel: name, copiedLabel: w.t("copied"), size: "small" });
  return { node, text: new LiveProp(node, "text") };
}

export class Frame {
  readonly node: ElementNode<"ui-stack">;
  /** The server's state, as the header's badge. */
  private readonly status: LiveProp<"ui-page-header", "badge">;
  /** Its version, as the header's meta line. */
  private readonly version: LiveProp<"ui-page-header", "meta">;
  private readonly pid = new LiveText("");
  /** Tooltip: when the server started. */
  private readonly uptime = new Fact();
  /** Tooltip: the computer's cores and memory. */
  private readonly usage = new Fact();
  /** Tooltip: the sampling period. */
  private readonly sampled = new Fact();
  /** The line under the page: when the server started and how often it is sampled. */
  private readonly about = new LiveText("");
  private readonly lan = new Holder<FrameEnv>();
  private readonly publicIp = new Holder<FrameEnv>();
  private readonly reveal: Reveal = { shown: false };
  /** Counts the times the tab was hidden with the public IP shown: its part is keyed by it, so built again, masked. */
  private masks = 0;
  private readonly alertChip: AlertChip;
  private readonly tabs: { page: PageId; label: LiveProp<"ui-tab", "label">; current: LiveProp<"ui-tab", "current"> }[];
  private readonly range: LiveProp<"ui-segmented", "value">;

  constructor(env: FrameEnv, actions: FrameActions, body: ElementNode) {
    const w = env.words;
    this.alertChip = new AlertChip(env.formats.locale);
    const facts = el("ui-page-meta", {}, [small(this.pid), this.uptime.node, this.usage.node, this.lan.node, this.publicIp.node, this.alertChip.node, this.sampled.node]);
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
    // The tab's one header: the server, its state and facts, and the range, which every page follows.
    const header = el("ui-page-header", { title: w.t("serverName"), icon: "activity", badge: { label: w.t("notSampled"), tone: "neutral" } }, [
      facts,
      el("ui-page-toolbar", { label: w.t("rangeLabel") }, [segmented]),
    ]);
    this.status = new LiveProp(header, "badge");
    this.version = new LiveProp(header, "meta");
    // The pages' tabs under it; each page puts its own controls first (pages/*.ts). The strip and
    // the page are one node after the header, so the shell scrolls that node under a still header
    // (a headed page pins its header only above a single body); the strip scrolls with the page.
    this.node = el("ui-stack", { gap: 0 }, [
      header,
      el("ui-stack", { gap: 0 }, [
        el("ui-stack", { padInline: 3, padBlock: 1 }, [strip]),
        el("ui-stack", { pad: 3, gap: 3 }, [body, el("ui-text", { size: "small", emphasis: "low" }, [this.about.node])]),
      ]),
    ]);
  }

  /** The tab was hidden: a public IP that was shown is masked at the next update, as at a mount. */
  remask(): void {
    if (this.reveal.shown) this.masks += 1;
  }

  /** The records that bring the frame up to `env`. */
  update(env: FrameEnv): MutationRecord[] {
    const w = env.words;
    const f = env.formats;
    const p = env.state.processes;
    const sampled = p?.sampledAt ?? null;
    const server = p?.server ?? null;
    const records: MutationRecord[] = [
      ...this.status.set(sampled !== null ? { label: w.t("up"), tone: "success" } : { label: w.t("notSampled"), tone: "neutral" }),
      ...this.version.set(server?.version ? w.t("version", { version: server.version }) : null),
      ...this.pid.set(server ? w.t("pid", { pid: String(server.pid) }) : ""),
      ...(server && sampled !== null && server.startedAt > 0
        ? this.uptime.set(w.t("uptime", { duration: f.duration(sampled - server.startedAt) }), w.t("uptimeTip", { since: f.when(server.startedAt, env.now) }))
        : this.uptime.set("", "")),
      ...this.usage.set(
        p ? w.t("usage", { cpu: f.percent(p.totals.cpuPercent), memory: f.bytes(p.totals.rssBytes) }) : "",
        p && p.machine.cpus > 0 ? w.t("machine", { cores: w.plural("cores", p.machine.cpus), memory: f.bytes(p.machine.memoryBytes) }) : "",
      ),
      ...(p && sampled !== null ? this.sampled.set(w.t("sampled", { time: f.clock(sampled) }), w.t("sampledTip", { seconds: p.intervalSeconds })) : this.sampled.set("", "")),
      ...this.about.set(p && server && server.startedAt > 0 ? w.t("about", { since: f.when(server.startedAt, env.now), seconds: p.intervalSeconds }) : ""),
      ...this.lan.show(env.state.addresses?.lan ? "lan" : `none:${String(env.state.addresses !== null)}`, lanPart, env),
      ...this.publicIp.show(`${publicIpShape(env.state.addresses)}:${String(this.masks)}`, (e) => publicIpPart(e, this.reveal), env),
      ...this.alertChip.update({ alerts: env.state.alerts, words: w, formats: f }),
      ...this.range.set(env.state.range),
    ];
    for (const t of this.tabs) records.push(...t.label.set(pageLabel(env, t.page)), ...t.current.set(t.page === env.page));
    return records;
  }
}
