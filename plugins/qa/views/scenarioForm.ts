// **New scenario** and **Edit** (the mockup's page `QA tab - scenario form`): the scenario's fields
// in the centre pane, Save through the backend's `saveScenario` (with the scenario's `id` when
// editing; saving a proposed scenario accepts it), the backend's refusal told inline, and Cancel.
//
// Its shape is a column: the page header, the fields in a `ui-scroll`, and a footer that does not
// scroll (why Save was refused, then Cancel and Save), so Save stays in sight in a short window.
// The shell gives the scroll box the room left when that column is the tab's body or sits in a
// splitter's region (wiki: UI guidelines › Patterns, Forms).
//
// The fields belong to the shell (it shows what the person types): the form keeps their values from
// `input` and is built once, so the tab's reads never redraw it. Only the message, a required
// field's error and the Save button change, each in a place of its own.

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
  /** **Back**, above a form shown alone when there is a list to go back to. */
  back?: () => void;
}

/** The fields a scenario cannot be saved without: what each says when empty, and the most characters the backend takes. */
const REQUIRED = { name: { missing: "fNameMissing", max: 120 }, script: { missing: "fScriptMissing", max: 60 } } as const;
type Required = keyof typeof REQUIRED;
const REQUIRED_KEYS = Object.keys(REQUIRED) as Required[];

/** Why the scenario was not saved, above the buttons. */
function messageOf(error: string): ElementNode {
  return el("ui-stack", { padInline: 4, padBlock: 2 }, [el("ui-panel", { tone: "danger" }, [el("ui-text", { size: "small" }, [error])])]);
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
  /** What is said above the buttons, and its node. */
  private shown: string | null;
  private message: ElementNode | null;
  /** The required fields that say they are empty. */
  private readonly missing: Set<Required>;
  private readonly required: Record<Required, ElementNode<"ui-text-field">>;

  /** `start`: what the fields hold (the scenario's own by default), or the form this one replaces (the layout changed), whose values and messages it takes. */
  constructor(editing: ScenarioRow | null, s: Strings, actions: FormActions, start: Draft | ScenarioForm = draftOf(editing), folders: readonly string[] = []) {
    const from = start instanceof ScenarioForm ? start : null;
    this.editing = editing;
    this.s = s;
    this.actions = actions;
    this.folders = folders;
    this.draft = start instanceof ScenarioForm ? start.values() : { ...start };
    this.missing = new Set(from?.missing);
    this.shown = from?.shown ?? null;
    this.message = this.shown === null ? null : messageOf(this.shown);
    // A row: it keeps its height in the column, where a stack would take a share of the room left.
    this.messageHost = el("ui-row", {}, this.message ? [this.message] : []);
    this.saveLabel = text(s.t("save"));
    this.saveButton = el("ui-button", { tone: "primary", icon: "save" }, [this.saveLabel], { press: () => this.submit() });
    this.required = { name: this.requiredField("name", s.t("fName"), s.t("fNameHint")), script: this.requiredField("script", s.t("fScript"), s.t("fScriptHint")) };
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
    this.shown = error;
    this.message = error === null ? null : messageOf(error);
    if (this.message) records.push(insert(this.messageHost, 0, this.message));
    if (records.length > 0) send(...records);
  }

  /** Save is pressed and waits for the backend, or is free again. */
  setSaving(saving: boolean): void {
    send(setProp(this.saveButton, "disabled", saving), setText(this.saveLabel, this.s.t(saving ? "saving" : "save")));
  }

  /** Save, or Enter in a field: nothing is sent while a required field is empty, and each empty one says so. */
  private submit(): void {
    const input = this.input();
    const empty = REQUIRED_KEYS.filter((key) => input[key] === "");
    this.flag(empty);
    this.showError(null);
    if (empty.length === 0) this.actions.save(input);
  }

  /** Says at each field of `empty` that it is empty, and nothing at the other required fields. */
  private flag(empty: readonly Required[]): void {
    const records = [];
    for (const key of REQUIRED_KEYS) {
      const on = empty.includes(key);
      if (on === this.missing.has(key)) continue;
      if (on) this.missing.add(key);
      else this.missing.delete(key);
      records.push(setProp(this.required[key], "error", on ? this.s.t(REQUIRED[key].missing) : null));
    }
    if (records.length > 0) send(...records);
  }

  /** A required field, of at most the backend's count of characters: once typed in, it no longer says it is empty. */
  private requiredField(key: Required, label: string, hint: string): ElementNode<"ui-text-field"> {
    const error = this.missing.has(key) ? { error: this.s.t(REQUIRED[key].missing) } : {};
    const onInput = ({ value }: { value: string }) => {
      this.draft[key] = value;
      if (value.trim() !== "" && this.missing.has(key)) this.flag([...this.missing].filter((k) => k !== key));
    };
    return el("ui-text-field", { label, hint, value: this.draft[key], maxLength: REQUIRED[key].max, ...error }, [], { input: onInput, submit: () => this.submit() });
  }

  private field(label: string, hint: string | null, key: keyof Draft, area?: number): ElementNode {
    const value = this.draft[key];
    const onInput = ({ value: v }: { value: string }) => { this.draft[key] = v; };
    const props = { label, value, ...(hint ? { hint } : {}) };
    if (area) return el("ui-text-area", { ...props, rows: area }, [], { input: onInput });
    return el("ui-text-field", props, [], { input: onInput, submit: () => this.submit() });
  }

  /** The Folder field: free text, the existing folders offered as options that narrow as one types. */
  private folderField(): ElementNode {
    return el(
      "ui-combobox",
      { label: this.s.t("fFolder"), value: this.draft.dir, options: this.folders.map((value) => ({ value, icon: "folder" })), hint: this.s.t("fFolderHint") },
      [],
      { input: ({ value }: { value: string }) => { this.draft.dir = value; }, submit: () => this.submit() },
    );
  }

  private draw(): ElementNode {
    const s = this.s;
    const title = this.editing ? s.t("formEdit") : s.t("formNew");
    const back = this.actions.back;
    return el("ui-stack", { gap: 0 }, [
      ...(back ? [el("ui-row", { padInline: 4, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [s.t("back")], { press: back })])] : []),
      el("ui-page-header", { title, meta: s.t("formNote") }, []),
      // The scroll box is this stack's own child: only there does the shell give it the room left.
      el("ui-scroll", { label: s.t("formFields") }, [
        el("ui-stack", { gap: 4, pad: 4 }, [
          this.required.name,
          this.folderField(),
          this.required.script,
          this.field(s.t("fTags"), s.t("fTagsHint"), "tags"),
          this.field(s.t("fGoal"), null, "goal", 3),
          this.field(s.t("fSteps"), null, "steps", 5),
          this.field(s.t("fExpected"), null, "expected", 3),
        ]),
      ]),
      el("ui-divider"),
      this.messageHost,
      el("ui-row", { gap: 2, justify: "end", padInline: 4, padBlock: 2 }, [
        el("ui-button", { emphasis: "low" }, [s.t("cancel")], { press: () => this.actions.cancel() }),
        this.saveButton,
      ]),
    ]);
  }
}
