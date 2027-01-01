// The tab's two looks of ComfyUI itself: the slim bar above its interface while it runs, and the
// place that starts it when it does not. Only `ui-*` components; what a press does is the tab's.

import { el, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import type { ComfyState } from "../shared/types.ts";
import { activeImage, shortPrompt, startFolder, vramText, type Phase } from "./model.ts";
import type { Strings } from "./strings.ts";

export interface BarActions {
  start(): void;
  stopComfy(): void;
  stopRun(job: string): void;
  workflows(): void;
  reload(): void;
  changeFolder(): void;
  startForAgents(on: boolean): void;
}

const small = (text: string) => el("ui-text", { size: "small", emphasis: "low" }, [text]);

/** The run going and the queue, as facts; the run Papote queued, if any, for Stop run. */
function current(st: ComfyState, s: Strings): { facts: ElementNode[]; ours: string | null } {
  const job = st.current;
  const image = job ? activeImage(job) : null;
  const facts: ElementNode[] = [];
  if (job && image) {
    const who = job.byAgent && job.title ? ` ${s.t("makingFor", { agent: job.title })}` : "";
    facts.push(el("ui-text", { size: "small", truncate: true }, [`${s.t("making", { prompt: shortPrompt(job.prompt, 40) })}${who}`]));
    if (image.state === "running" && image.startedAt !== null) facts.push(el("ui-time", { at: image.startedAt, mode: "duration" }));
  } else {
    // A run Papote did not queue (the person's own, in ComfyUI's page) is named, never offered to stop.
    facts.push(small(st.queue && st.queue.running > 0 ? s.t("busyElsewhere") : s.t("idle")));
  }
  const queued = st.queue ? st.queue.running + st.queue.pending : 0;
  if (queued > 0) facts.push(small(s.t("queue", { count: queued })));
  return { facts, ours: job && image ? job.id : null };
}

/** The toolbar's entries: Agent workflows and Reload in the bar, the rest under More. */
export function barItems(st: ComfyState, s: Strings): ToolbarItem[] {
  const items: ToolbarItem[] = [
    { key: "workflows", label: s.t("agentWorkflowsCount", { on: st.workflowsOn }), icon: "workflow", show: "auto" },
    { key: "reload", label: s.t("reload"), icon: "refresh-cw", iconOnly: true },
  ];
  if (st.run?.live) items.push({ key: "stop", label: s.t("stopComfy"), icon: "power", show: "menu", danger: true });
  items.push({ key: "folder", label: s.t("changeFolder"), icon: "folder", show: "menu" });
  return items;
}

/**
 * The bar above ComfyUI's interface: a page header, whose toolbar keeps its room in a narrow tab
 * (a plain `ui-toolbar` in a row is squeezed to nothing there).
 */
export function bar(st: ComfyState, s: Strings, a: BarActions, stopping: boolean): ElementNode {
  const vram = vramText(st, s);
  const press = ({ key }: { key: string }) => {
    if (key === "workflows") a.workflows();
    else if (key === "reload") a.reload();
    else if (key === "stop") a.stopComfy();
    else if (key === "folder") a.changeFolder();
  };
  const { facts, ours } = current(st, s);
  const stopRun = ours === null ? [] : [
    el("ui-button", { label: s.t("stopRun"), icon: "square", size: "small", emphasis: "low", disabled: stopping }, [s.t("stopRun")], { press: () => a.stopRun(ours) }),
  ];
  return el("ui-page-header", { title: s.t("title"), icon: "image" }, [
    el("ui-page-meta", {}, [
      el("ui-status", { state: "running", ...(st.version ? { detail: `v${st.version}` } : {}) }, [s.t("running")]),
      el("ui-code", {}, [st.address]),
      ...facts,
      ...(vram ? [small(vram)] : []),
    ]),
    el("ui-page-toolbar", { label: s.t("actions"), overflowLabel: s.t("moreActions"), items: barItems(st, s) }, stopRun, { press }),
  ]);
}

/** ComfyUI not running, or starting: Start, the folder, and whether agents may start it. */
export function notRunning(st: ComfyState, phase: Phase, s: Strings, a: BarActions, busy: boolean): ElementNode {
  const folder = startFolder(st);
  const folderText = st.folder ?? (st.found ? s.t("foundFolder", { folder: st.found }) : s.t("noFolder"));
  const facts = el("ui-kv", { label: s.t("folder") }, [
    el("ui-kv-item", { label: s.t("folder"), mono: true }, [folderText]),
    ...(st.command ? [el("ui-kv-item", { label: s.t("command"), mono: true }, [st.command])] : []),
  ]);
  const starting = phase === "starting";
  const head = starting
    ? el("ui-empty", { title: s.t("startingTitle"), text: s.t("startingText", { address: st.address }), icon: "loader" }, [
      el("ui-button", { label: s.t("stopComfy"), icon: "power" }, [s.t("stopComfy")], { press: () => a.stopComfy() }),
    ])
    // With no folder, Start is greyed: the text says why, and the button that lifts it stands first.
    : el("ui-empty", { title: s.t("downTitle"), text: s.t(folder === null ? "downNoFolder" : "downText"), icon: "image" }, [
      ...(folder === null ? [el("ui-button", { label: s.t("chooseFolder"), icon: "folder", tone: "primary" }, [s.t("chooseFolder")], { press: () => a.changeFolder() })] : []),
      el("ui-button", { label: s.t("start"), icon: "play", ...(folder === null ? {} : { tone: "primary" }), disabled: busy || folder === null }, [s.t("start")], { press: () => a.start() }),
    ]);
  const agents = el("ui-checkbox", {
    label: s.t("startForAgents"), checked: st.startForAgents,
    detail: st.startedOnce ? s.t("startForAgentsDetail") : s.t("startForAgentsNever"),
  }, [], { change: ({ checked }) => a.startForAgents(checked) });
  return el("ui-stack", { gap: 4, pad: 4 }, [
    head,
    el("ui-stack", { gap: 3 }, [
      facts,
      el("ui-row", { gap: 2 }, [
        el("ui-button", { label: s.t("changeFolder"), icon: "folder", size: "small", disabled: starting }, [s.t("changeFolder")], { press: () => a.changeFolder() }),
        el("ui-button", { label: s.t("agentWorkflows"), icon: "workflow", size: "small", emphasis: "low" }, [s.t("agentWorkflowsCount", { on: st.workflowsOn })], { press: () => a.workflows() }),
      ]),
      agents,
    ]),
  ]);
}

/** The dialog that sets ComfyUI's folder: a whole path, checked again by the backend. */
export function folderDialog(s: Strings, value: string, error: string | null, busy: boolean, on: { input(v: string): void; submit(): void; close(): void }): ElementNode {
  return el("ui-form-dialog", { open: true, title: s.t("folderTitle"), submitLabel: s.t("folderSave"), cancelLabel: s.t("cancel"), busy, ...(error ? { error } : {}) }, [
    el("ui-text-field", { label: s.t("folderLabel"), value, placeholder: s.t("folderPlaceholder"), autoFocus: true, hint: s.t("folderHelp") }, [], { input: ({ value: v }) => on.input(v) }),
  ], { submit: () => on.submit(), close: () => on.close() });
}
