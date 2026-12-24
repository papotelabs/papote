// **New scenario** and **Edit** (the mockup's page `QA tab - scenario form`): the scenario's fields
// in the centre pane, Save through the backend's `saveScenario` (with the scenario's `id` when
// editing; saving a proposed scenario accepts it), the backend's refusal told inline, and Cancel.
//
// The fields belong to the shell (it shows what the person types): the form keeps their values from
// `input` and is built once, so the tab's reads never redraw it. Only the message and the Save
// button change, each in a place of its own.

import { el, insert, remove, send, setProp, setText, text, type ElementNode, type WireText } from "@papote/plugin/view";
import type { ScenarioInput, ScenarioRow } from "../shared/types.ts";
import type { Strings } from "./strings.ts";
import { cleanDir } from "./tree.ts";

/** What the fields hold. */
export interface Draft {
  name: string;
  /** The folder, `/`-separated, as typed. */
  dir: string;
  script: string;
  /** Comma separated, as typed. */
  tags: string;
  goal: string;
  /** One step per line, as typed. */
  steps: string;
  expected: string;
}

/** The form's start for a new scenario (in folder `dir`), or for editing `scenario`. */
export function draftOf(scenario: ScenarioRow | null, dir = ""): Draft {
  if (!scenario) return { name: "", dir, script: "", tags: "", goal: "", steps: "", expected: "" };
  return {
    name: scenario.name, dir: scenario.dir, script: scenario.script, tags: scenario.tags.join(", "),
    goal: scenario.goal, steps: scenario.steps.join("\n"), expected: scenario.expected,
  };
}

/** The tags of a comma separated text: trimmed, none empty, none twice. */
export function splitTags(typed: string): string[] {
  return [...new Set(typed.split(",").map((t) => t.trim()).filter((t) => t !== ""))];
}

/** The steps of a text of one step per line: trimmed, none empty. */
export function splitSteps(typed: string): string[] {
  return typed.split(/\r?\n/).map((t) => t.trim()).filter((t) => t !== "");
}

/** The `saveScenario` arguments for what the form holds; the backend checks the rest and says why not. The folder is sent for an edited scenario even when empty (moved to the top level). */
export function inputOf(d: Draft, id: string | null): ScenarioInput {
  const dir = cleanDir(d.dir);
  return {
    ...(id !== null ? { id } : {}),
    ...(id !== null || dir !== "" ? { dir } : {}),
    name: d.name.trim(), script: d.script.trim(), tags: splitTags(d.tags),
    goal: d.goal.trim(), steps: splitSteps(d.steps), expected: d.expected.trim(),
  };
}

export interface FormActions {
  save(input: ScenarioInput): void;
  cancel(): void;
}

export class ScenarioForm {
  readonly node: ElementNode;
  /** The scenario edited, null for a new one. */
  readonly editing: ScenarioRow | null;
  private readonly s: Strings;
  private readonly actions: FormActions;
  private readonly draft: Draft;
  /** The folders offered in the Folder field. */
  private readonly folders: readonly string[];
  private readonly messageHost: ElementNode;
  private readonly saveLabel: WireText;
  private readonly saveButton: ElementNode<"ui-button">;
  private message: ElementNode | null = null;

  /** `start`: what the fields hold, the scenario's own by default. */
  constructor(editing: ScenarioRow | null, s: Strings, actions: FormActions, start: Draft = draftOf(editing), folders: readonly string[] = []) {
    this.editing = editing;
    this.s = s;
    this.actions = actions;
    this.folders = folders;
    this.draft = { ...start };
    this.messageHost = el("ui-stack", { gap: 0 }, []);
    this.saveLabel = text(s.t("save"));
    this.saveButton = el("ui-button", { tone: "primary", icon: "save" }, [this.saveLabel], { press: () => this.actions.save(this.input()) });
    this.node = this.draw();
  }

  /** What the fields hold now. */
  values(): Draft {
    return { ...this.draft };
  }

  /** The arguments Save sends. */
  input(): ScenarioInput {
    return inputOf(this.draft, this.editing?.id ?? null);
  }

  /** Shows `error` (or nothing) above the buttons. */
  showError(error: string | null): void {
    const records = [];
    if (this.message) records.push(remove(this.messageHost, 0));
    this.message = error === null ? null : el("ui-panel", { tone: "danger" }, [el("ui-text", { size: "small" }, [error])]);
    if (this.message) records.push(insert(this.messageHost, 0, this.message));
    if (records.length > 0) send(...records);
  }

  /** Save is pressed and waits for the backend, or is free again. */
  setSaving(saving: boolean): void {
    send(setProp(this.saveButton, "disabled", saving), setText(this.saveLabel, this.s.t(saving ? "saving" : "save")));
  }

  private field(label: string, hint: string | null, key: keyof Draft, area?: number): ElementNode {
    const value = this.draft[key];
    const onInput = ({ value: v }: { value: string }) => { this.draft[key] = v; };
    const props = { label, value, ...(hint ? { hint } : {}) };
    if (area) return el("ui-text-area", { ...props, rows: area }, [], { input: onInput });
    return el("ui-text-field", props, [], { input: onInput, submit: () => this.actions.save(this.input()) });
  }

  /** The Folder field: free text, the existing folders offered as options that narrow as one types. */
  private folderField(): ElementNode {
    return el(
      "ui-combobox",
      { label: this.s.t("fFolder"), value: this.draft.dir, options: this.folders.map((value) => ({ value, icon: "folder" })), hint: this.s.t("fFolderHint") },
      [],
      { input: ({ value }: { value: string }) => { this.draft.dir = value; }, submit: () => this.actions.save(this.input()) },
    );
  }

  private draw(): ElementNode {
    const s = this.s;
    const title = this.editing ? s.t("formEdit") : s.t("formNew");
    return el("ui-stack", { gap: 0 }, [
      el("ui-page-header", { title, meta: s.t("formNote") }, []),
      el("ui-stack", { gap: 4, pad: 4 }, [
        this.field(s.t("fName"), s.t("fNameHint"), "name"),
        this.folderField(),
        this.field(s.t("fScript"), s.t("fScriptHint"), "script"),
        this.field(s.t("fTags"), s.t("fTagsHint"), "tags"),
        this.field(s.t("fGoal"), null, "goal", 3),
        this.field(s.t("fSteps"), null, "steps", 5),
        this.field(s.t("fExpected"), null, "expected", 3),
        this.messageHost,
        el("ui-row", { gap: 2, justify: "end" }, [
          el("ui-button", { emphasis: "low" }, [s.t("cancel")], { press: () => this.actions.cancel() }),
          this.saveButton,
        ]),
      ]),
    ]);
  }
}
