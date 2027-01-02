// The tab's models (mockup 1 in .papote/mockups/ollama): one row a model on this computer, its
// state (loaded, with its memory, processor and when it unloads; on disk; loading; deleting), its
// size and age, Load or Unload, and a ⋯ menu with Update and Delete…; then the Delete
// confirmation (mockup 5). No "New conversation with it" and no Details: a plugin view cannot
// open a conversation on a given model, and the details are the next step.

import { el, type Child, type ElementNode } from "@papote/plugin/view";
import type { LocalModel, OllamaState, RunningModel } from "../shared/types.ts";
import type { Actions } from "./actions.ts";
import { detailOf, expiryOf, isoMs, processorText, rowState, sizeText, type RowState } from "./model.ts";
import type { Strings } from "./strings.ts";

const small = (children: readonly Child[]) => el("ui-text", { size: "small", emphasis: "low" }, children);

const STATUS: Record<RowState, { state: "succeeded" | "idle" | "running" | "stopping"; word: "loaded" | "onDisk" | "loadingState" | "deleting" }> = {
  loaded: { state: "succeeded", word: "loaded" },
  onDisk: { state: "idle", word: "onDisk" },
  loading: { state: "running", word: "loadingState" },
  deleting: { state: "stopping", word: "deleting" },
};

/** `3.1 GB in memory · 100% GPU · unloads in 4 min`, the time a `ui-time` that keeps itself current. */
function memoryLine(m: RunningModel, s: Strings, now: number): ElementNode {
  const facts = [s.t("inMemory", { size: sizeText(m.size, s) })];
  const gpu = processorText(m, s);
  if (gpu !== "–") facts.push(gpu);
  const expiry = expiryOf(m.expiresAt, now);
  if (expiry.kind === "at") {
    const time = () => el("ui-time", { at: expiry.ms, mode: "relative", precision: "minute" });
    return small([`${facts.join(" · ")} · `, ...s.rich("unloadsIn", { time })]);
  }
  if (expiry.kind === "never") facts.push(s.t("staysLoaded"));
  if (expiry.kind === "past") facts.push(s.t("unloading"));
  return small([facts.join(" · ")]);
}

/** What the row's ⋯ menu and its Delete need: the menu opens on the button `anchor`. */
export interface RowMenus {
  open(model: LocalModel, anchor: ElementNode): void;
}

function row(m: LocalModel, st: OllamaState, s: Strings, acts: Actions, menus: RowMenus, now: number): ElementNode {
  const { state, running } = rowState(m.name, st);
  const look = STATUS[state];
  const detail = detailOf(m);
  const modified = isoMs(m.modifiedAt);
  const loaded = state === "loaded";
  const held = state === "deleting" || state === "loading" || acts.isBusy(`load:${m.name}`) || acts.isBusy(`unload:${m.name}`) || acts.isBusy(`delete:${m.name}`);
  const toggle = loaded
    ? el("ui-button", { size: "small", icon: "circle-stop", emphasis: "low", label: s.t("unloadLabel", { name: m.name }), disabled: held }, [s.t("unload")], { press: () => void acts.unload(m.name) })
    : el("ui-button", { size: "small", icon: "play", emphasis: "low", label: s.t("loadLabel", { name: m.name }), disabled: held }, [s.t("load")], { press: () => void acts.load(m.name) });
  const more = el("ui-icon-button", { icon: "ellipsis", label: s.t("moreFor", { name: m.name }), size: "small", disabled: state === "deleting" }, [], { press: () => { menus.open(m, more); } });
  return el("ui-table-row", { key: m.name }, [
    el("ui-stack", { gap: 0 }, [el("ui-text", { emphasis: "high" }, [m.name]), ...(detail ? [small([detail])] : [])]),
    el("ui-stack", { gap: 0 }, [
      el("ui-row", { gap: 1 }, [el("ui-status", { state: look.state }, [s.t(look.word)])]),
      running ? memoryLine(running, s, now) : small([s.t(state === "onDisk" ? "notInMemory" : look.word)]),
    ]),
    el("ui-text", {}, [sizeText(m.size, s)]),
    el("ui-text", {}, [modified === null ? "–" : s.ago(modified, now)]),
    el("ui-row", { gap: 1, justify: "end" }, [toggle, more]),
  ]);
}

/** The table of the models on this computer. */
export function modelsTable(st: OllamaState, models: readonly LocalModel[], s: Strings, acts: Actions, menus: RowMenus, now: number): ElementNode {
  const columns = [
    { label: s.t("colModel") },
    { label: s.t("colState") },
    { label: s.t("colSize"), align: "end" as const },
    { label: s.t("colUpdated"), hideBelow: "regular" as const },
    { label: s.t("colActions"), align: "end" as const },
  ];
  return el("ui-table", { label: s.t("modelsTable"), columns }, models.map((m) => row(m, st, s, acts, menus, now)));
}

/** The row's menu: Update (download again) and Delete…; Update is held while a download runs. */
export function rowMenu(m: LocalModel, anchor: ElementNode, s: Strings, o: { downloading: boolean; update: () => void; remove: () => void; close: () => void }): ElementNode {
  return el("ui-menu", { open: true, anchor: anchor.id, label: s.t("menuOf", { name: m.name }) }, [
    el("ui-menu-item", { label: s.t("update"), icon: "refresh-cw", disabled: o.downloading }, [], { select: o.update }),
    el("ui-divider"),
    el("ui-menu-item", { label: s.t("delete"), icon: "trash-2", danger: true }, [], { select: o.remove }),
  ], { close: o.close });
}

/**
 * Delete {name}? (mockup 5): the space freed said as "up to" its size, since a part another model
 * shares stays; Unload and delete when it is loaded.
 */
export function deleteConfirm(m: LocalModel, loaded: boolean, s: Strings, o: { busy: boolean; confirm: () => void; close: () => void }): ElementNode {
  const text = m.size === null ? s.t("deleteTextNoSize") : s.t("deleteText", { size: s.bytes(m.size) });
  return el("ui-confirm", {
    open: true, title: s.t("deleteTitle", { name: m.name }), text, tone: "danger", busy: o.busy,
    confirmLabel: s.t(loaded ? "unloadDelete" : "deleteConfirm"), cancelLabel: s.t("cancel"),
  }, [], { confirm: o.confirm, close: o.close });
}
