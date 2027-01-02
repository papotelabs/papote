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
// field's error, the Save button and the Runner script field's options (the Runner's scripts,
// read each time the form opens: runnerScripts.ts) change, each in a place of its own.

import { el, send, setProp, type ElementNode } from "@papote/plugin/view";
import { RequiredFields, SaveFeedback } from "@papote/plugin-common/saveform";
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

/** The Runner script field's options: one a script, with the Runner's icon. */
function scriptOptions(names: readonly string[]): { value: string; icon: string }[] {
  return names.map((value) => ({ value, icon: "play" }));
}

export interface FormActions {
  save(input: ScenarioInput): void;
  cancel(): void;
  /** **Back**, above a form shown alone when there is a list to go back to. */
  back?: () => void;
  /** What the fields hold changed (the person typed): the tab keeps it as a draft. */
  changed?: (values: Draft) => void;
}

/** The fields a scenario cannot be saved without: what each says when empty, and the most characters the backend takes. */
const REQUIRED = { name: { missing: "fNameMissing", max: 120 }, script: { missing: "fScriptMissing", max: 60 } } as const;
type Required = keyof typeof REQUIRED;

export class ScenarioForm {
  readonly node: ElementNode;
  /** The scenario edited, null for a new one. */
  readonly editing: ScenarioRow | null;
  private readonly s: Strings;
  private readonly actions: FormActions;
  private readonly draft: Draft;
  /** The folders offered in the Folder field. */
  private readonly folders: readonly string[];
  /** The Runner's scripts offered in the Runner script field, until `setScripts` sends others. */
  private readonly scripts: readonly string[];
  /** The Runner script field, drawn once. */
  private scriptNode: ElementNode<"ui-combobox"> | null = null;
  private readonly feedback: SaveFeedback;
  private readonly required: RequiredFields<Required>;

  /** `start`: what the fields hold (the scenario's own by default), or the form this one replaces (the layout changed), whose values and messages it takes. */
  constructor(editing: ScenarioRow | null, s: Strings, actions: FormActions, start: Draft | ScenarioForm = draftOf(editing), folders: readonly string[] = [], scripts: readonly string[] = []) {
    const from = start instanceof ScenarioForm ? start : null;
    this.editing = editing;
    this.s = s;
    this.actions = actions;
    this.folders = folders;
    this.scripts = scripts;
    this.draft = start instanceof ScenarioForm ? start.values() : { ...start };
    this.feedback = new SaveFeedback({ save: s.t("save"), saving: s.t("saving") }, () => this.submit(), from?.feedback.shown ?? null);
    this.required = new RequiredFields({ name: s.t(REQUIRED.name.missing), script: s.t(REQUIRED.script.missing) }, from?.required);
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
    this.feedback.showError(error);
  }

  /** Save is pressed and waits for the backend, or is free again. */
  setSaving(saving: boolean): void {
    this.feedback.setSaving(saving);
  }

  /** Offers `names` in the Runner script field, in place of what it offered; what is typed stays. */
  setScripts(names: readonly string[]): void {
    if (this.scriptNode) send(setProp(this.scriptNode, "options", scriptOptions(names)));
  }

  /** Save, or Enter in a field: nothing is sent while a required field is empty, and each empty one says so. */
  private submit(): void {
    const filled = this.required.check(this.draft);
    this.showError(null);
    if (filled) this.actions.save(this.input());
  }

  /** What a required field does: its value, its limit and error, and its events. Once typed in, it no longer says it is empty. */
  private requiredParts(key: Required, label: string, hint: string) {
    const onInput = ({ value }: { value: string }) => {
      this.set(key, value);
      this.required.typed(key, value);
    };
    const props = { label, hint, value: this.draft[key], maxLength: REQUIRED[key].max, ...this.required.props(key) };
    return { props, on: { input: onInput, submit: () => this.submit() } };
  }

  /** A required text field, of at most the backend's count of characters. */
  private requiredField(key: Required, label: string, hint: string): ElementNode<"ui-text-field"> {
    const { props, on } = this.requiredParts(key, label, hint);
    return this.required.bind(key, el("ui-text-field", props, [], on));
  }

  /** The Runner script field: required and free text, the workspace's Runner scripts offered as options that narrow as one types. */
  private scriptField(): ElementNode {
    const { props, on } = this.requiredParts("script", this.s.t("fScript"), this.s.t("fScriptHint"));
    const node = el("ui-combobox", { ...props, options: scriptOptions(this.scripts) }, [], on);
    this.scriptNode = node;
    // RequiredFields only sets the field's `error`, which a combobox takes as a text field does.
    return this.required.bind("script", node as unknown as ElementNode<"ui-text-field">);
  }

  private field(label: string, hint: string | null, key: keyof Draft, area?: number): ElementNode {
    const value = this.draft[key];
    const onInput = ({ value: v }: { value: string }) => { this.set(key, v); };
    const props = { label, value, ...(hint ? { hint } : {}) };
    if (area) return el("ui-text-area", { ...props, rows: area, keep: `form.${key}` }, [], { input: onInput });
    return el("ui-text-field", props, [], { input: onInput, submit: () => this.submit() });
  }

  /** The Folder field: free text, the existing folders offered as options that narrow as one types. */
  private folderField(): ElementNode {
    return el(
      "ui-combobox",
      { label: this.s.t("fFolder"), value: this.draft.dir, options: this.folders.map((value) => ({ value, icon: "folder" })), hint: this.s.t("fFolderHint") },
      [],
      { input: ({ value }: { value: string }) => { this.set("dir", value); }, submit: () => this.submit() },
    );
  }

  /** A field was typed in. */
  private set(key: keyof Draft, value: string): void {
    this.draft[key] = value;
    this.actions.changed?.(this.values());
  }

  private draw(): ElementNode {
    const s = this.s;
    const title = this.editing ? s.t("formEdit") : s.t("formNew");
    const back = this.actions.back;
    // Back, the fields and the footer (the shared one's) pad inline by 3, as the page header does.
    return el("ui-stack", { gap: 0 }, [
      ...(back ? [el("ui-row", { padInline: 3, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [s.t("back")], { press: back })])] : []),
      el("ui-page-header", { title, meta: s.t("formNote") }, []),
      // The scroll box is this stack's own child: only there does the shell give it the room left.
      el("ui-scroll", { label: s.t("formFields"), keep: "form.fields" }, [
        el("ui-stack", { gap: 4, pad: 3 }, [
          this.requiredField("name", s.t("fName"), s.t("fNameHint")),
          this.folderField(),
          this.scriptField(),
          this.field(s.t("fTags"), s.t("fTagsHint"), "tags"),
          this.field(s.t("fGoal"), null, "goal", 3),
          this.field(s.t("fSteps"), null, "steps", 5),
          this.field(s.t("fExpected"), null, "expected", 3),
        ]),
      ]),
      ...this.feedback.footer(s.t("cancel"), () => this.actions.cancel()),
    ]);
  }
}
