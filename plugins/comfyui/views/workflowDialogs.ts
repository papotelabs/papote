// The Agent workflows screen's dialogs: add a workflow (its API-format text, name, id and what
// the model reads), replace its file, edit its name, description and defaults, add an input, and
// remove it. Each keeps its fields as typed; the backend checks them all again.

import { el, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Literal, WorkflowItem } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

/** The dialog open, and what its fields hold. */
export type Dialog =
  | { kind: "add"; text: string; name: string; id: string; idTouched: boolean; description: string; source: string }
  | { kind: "replace"; wf: WorkflowItem; text: string; source: string }
  | { kind: "edit"; wf: WorkflowItem; name: string; description: string; defaults: Record<string, string> }
  | { kind: "input"; wf: WorkflowItem; literals: Literal[]; pick: string; name: string }
  | { kind: "remove"; wf: WorkflowItem };

/** The fields any dialog may change; each event names only what changed. */
export type DialogPatch = Partial<{
  name: string;
  id: string;
  idTouched: boolean;
  description: string;
  text: string;
  source: string;
  defaults: Record<string, string>;
  pick: string;
}>;

export interface DialogEvents {
  /**
   * A field changed: only its new value, merged into the dialog as it is now. Answers the values
   * filled in for the person (an id that follows the name), which the dialog sets in its fields.
   */
  change(patch: DialogPatch): DialogPatch | void;
  submit(): void;
  close(): void;
}

type Field = ElementNode<"ui-text-field">;

const field = (label: string, value: string, input: (v: string) => void, extra: Record<string, unknown> = {}): Field =>
  el("ui-text-field", { label, value, ...extra }, [], { input: ({ value: v }) => input(v) });

const area = (label: string, value: string, rows: number, input: (v: string) => void, hint?: string) =>
  el("ui-text-area", { label, value, rows, ...(hint ? { hint } : {}) }, [], { input: ({ value: v }) => input(v) });

/** The `name` of an input from a field's name: `noise_seed`, `cfg`. */
export const inputNameOf = (field: string) => field.toLowerCase().replace(/[^a-z0-9_]+/g, "_").replace(/^[^a-z]+/, "").slice(0, 40);

/**
 * Tells `on` of a change and sets what was filled in for the person in its field, in place: the
 * dialog is never drawn again while typed in, which would take the caret and select the field.
 */
function teller(on: DialogEvents, shown: Partial<Record<"id" | "name", Field>>) {
  return (patch: DialogPatch, fill: DialogPatch = {}) => {
    const filled = { ...fill, ...(on.change({ ...patch, ...fill }) ?? {}) };
    const records = (["id", "name"] as const).flatMap((k) => {
      const node = shown[k];
      const value = filled[k];
      return node && typeof value === "string" ? [setProp(node, "value", value)] : [];
    });
    if (records.length) send(...records);
  };
}

function fields(d: Dialog, s: Strings, on: DialogEvents): ElementNode[] {
  const shown: Partial<Record<"id" | "name", Field>> = {};
  const tell = teller(on, shown);
  switch (d.kind) {
    case "add":
      shown.id = field(s.t("wfId"), d.id, (id) => tell({ id, idTouched: true }));
      return [
        field(s.t("wfName"), d.name, (name) => tell({ name }), { autoFocus: true }),
        shown.id,
        area(s.t("wfDescription"), d.description, 3, (description) => tell({ description }), s.t("wfDescriptionHelp")),
        area(s.t("wfFile"), d.text, 8, (text) => tell({ text }), s.t("wfFileHelp")),
        field(s.t("wfSource"), d.source, (source) => tell({ source })),
      ];
    case "replace":
      return [
        area(s.t("wfFile"), d.text, 10, (text) => tell({ text }), s.t("wfFileHelp")),
        field(s.t("wfSource"), d.source, (source) => tell({ source })),
      ];
    case "edit": {
      const values = { ...d.defaults };
      return [
        field(s.t("wfName"), d.name, (name) => tell({ name }), { autoFocus: true }),
        area(s.t("wfDescription"), d.description, 3, (description) => tell({ description }), s.t("wfDescriptionHelp")),
        ...d.wf.inputs.filter((i) => i.name !== "prompt").map((i) =>
          field(`${s.t("wfDefault")}: ${i.name}`, d.defaults[i.name] ?? "", (v) => {
            values[i.name] = v;
            tell({ defaults: { ...values } });
          }, i.name === "seed" ? { placeholder: s.t("wfRandom") } : {})),
      ];
    }
    case "input": {
      const options = d.literals.map((l) => ({ value: `${l.node}\u0000${l.field}`, label: l.label }));
      let named = d.name;
      shown.name = field(s.t("wfNameInput"), d.name, (name) => { named = name; tell({ name }); });
      return [
        el("ui-select", { label: s.t("wfField"), options, ...(d.pick ? { value: d.pick } : {}) }, [], {
          change: ({ value }) => tell({ pick: value }, named ? {} : { name: inputNameOf(value.split("\u0000")[1] ?? "") }),
        }),
        shown.name,
      ];
    }
    case "remove":
      return [];
  }
}

const TITLES = { add: "wfAddTitle", replace: "wfReplaceTitle", edit: "wfEdit", input: "wfAddInput" } as const;
const SUBMITS = { add: "wfSave", replace: "wfSaveReplace", edit: "wfSaveEdit", input: "wfAddInput" } as const;

/** The open dialog. */
export function dialogNode(d: Dialog, s: Strings, error: string | null, busy: boolean, on: DialogEvents): ElementNode {
  if (d.kind === "remove") {
    // A confirm has no error line: why the removal failed is its body's last line.
    const why = error ? [el("ui-text", { tone: "danger" }, [error])] : [];
    return el("ui-confirm", { open: true, title: s.t("wfRemoveTitle", { name: d.wf.name }), text: s.t("wfRemoveText"), confirmLabel: s.t("wfRemove"), cancelLabel: s.t("cancel"), tone: "danger", busy }, why, {
      confirm: () => on.submit(), close: () => on.close(),
    });
  }
  return el("ui-form-dialog", { open: true, title: s.t(TITLES[d.kind]), size: "regular", submitLabel: s.t(SUBMITS[d.kind]), cancelLabel: s.t("cancel"), busy, ...(error ? { error } : {}) },
    fields(d, s, on), { submit: () => on.submit(), close: () => on.close() });
}
