// **New script** and **Edit** (wiki: Runner plugin, Scripts; the mockup's page `script-form`): a
// form of a script's fields, the name, the command line, the folder relative to the workspace, the
// environment additions as name and value pairs, and whether an agent runs it in its own folder
// (a Git worktree, the `worktree` mark). Save writes it through the
// backend's `save`, which records it as the person's: what is saved here can start at once.
//
// Its shape is a column: the page header, the fields in a `ui-scroll`, and a footer that does not
// scroll (why Save was refused, then Cancel and Save), so Save stays in sight in a short window.
// The shell gives the scroll box the room left when that column is the tab's body or sits in a
// splitter's region (wiki: UI guidelines › Patterns, Forms).
//
// The fields belong to the shell (it shows what the person types): the form keeps their values
// from `input` and is built once, so the tab's reads of the list never redraw it. Only the
// variables, the message, a field's error and the Save button change, each in a place of its own.

import { el, insert, remove, send, setProp, setText, text, type Child, type ElementNode, type KvEntry, type WireText } from "@papote/plugin/view";
import { isLive, type Entry, type EnvVar } from "./model.ts";
import type { Strings } from "./strings.ts";

/** What the form starts with. */
export interface Draft {
  name: string;
  line: string;
  cwd: string;
  env: EnvVar[];
  /** An agent's start runs it in the agent's own folder. */
  worktree: boolean;
}

/** The arguments of the backend's `save`, or why the form cannot send them. */
export type SaveArgs = { ok: true; args: Record<string, unknown> } | { ok: false; error: string };

/**
 * The `save` arguments for what the form holds. A pair with neither name nor value is left out; a
 * value without a name, or a name twice, is refused here. The rest (an empty name, `..`, a
 * `PAPOTE_` name) the backend checks, and says why.
 */
export function saveArgs(d: Draft, previous: string | null, w: Strings): SaveArgs {
  const env: Record<string, string> = {};
  for (const [rawName, value] of d.env) {
    const name = rawName.trim();
    if (name === "" && value === "") continue;
    if (name === "") return { ok: false, error: w.t("form.envNoName") };
    if (Object.hasOwn(env, name)) return { ok: false, error: w.t("form.envDuplicate", { name }) };
    env[name] = value;
  }
  const args: Record<string, unknown> = { name: d.name.trim(), command: d.line.trim() };
  if (d.cwd.trim() !== "") args.cwd = d.cwd.trim();
  if (Object.keys(env).length > 0) args.env = env;
  if (d.worktree) args.worktree = true;
  if (previous !== null) args.previous = previous;
  return { ok: true, args };
}

/** The form's start for a new script, or for editing `entry`. */
export function draftOf(entry: Entry | null): Draft {
  if (!entry) return { name: "", line: "", cwd: "", env: [], worktree: false };
  const from = entry.valid ? entry : entry.draft;
  return { name: entry.name ?? "", line: from.line, cwd: from.cwd ?? "", env: from.env.map(([n, v]) => [n, v]), worktree: from.worktree };
}

export interface FormActions {
  save(args: Record<string, unknown>): void;
  cancel(): void;
  askDelete(): void;
  /** **All scripts**, above a form shown alone when there is a list to go back to. */
  back?: () => void;
}

/** The fields a script cannot be saved without, and what each says when empty. */
const REQUIRED = { name: "form.nameMissing", line: "form.commandMissing" } as const;
export type Required = keyof typeof REQUIRED;
const REQUIRED_KEYS = Object.keys(REQUIRED) as Required[];

/** Why the script was not saved, above the buttons. */
function messageOf(error: string): ElementNode {
  return el("ui-stack", { padInline: 3, padBlock: 2 }, [el("ui-panel", { tone: "danger" }, [el("ui-text", { size: "small" }, [error])])]);
}

export class ScriptForm {
  readonly node: ElementNode;
  /** The script edited, null for a new one. */
  readonly editing: Entry | null;
  private readonly path: string;
  private readonly w: Strings;
  private readonly actions: FormActions;
  private readonly draft: Draft;
  /** The environment editor's rows, as typed. */
  private pairs: KvEntry[];
  private readonly messageHost: ElementNode;
  private readonly saveLabel: WireText;
  private readonly saveButton: ElementNode<"ui-button">;
  /** What is said above the buttons, and its node. */
  private shown: string | null;
  private message: ElementNode | null;
  /** The required fields that say they are empty. */
  private readonly missing: Set<Required>;
  private readonly required: Record<Required, ElementNode<"ui-text-field">>;

  /** `from`: a form this one replaces (the layout changed): it starts with what that one holds and says. */
  constructor(editing: Entry | null, path: string, w: Strings, actions: FormActions, from?: ScriptForm) {
    this.editing = editing;
    this.path = path;
    this.w = w;
    this.actions = actions;
    const start = from?.values() ?? draftOf(editing);
    this.draft = { ...start, env: start.env.map(([n, v]) => [n, v]) };
    this.pairs = this.draft.env.map(([name, value]) => ({ name, value }));
    this.missing = new Set(from?.missing);
    this.shown = from?.shown ?? null;
    this.message = this.shown === null ? null : messageOf(this.shown);
    // A row: it keeps its height in the column, where a stack would take a share of the room left.
    this.messageHost = el("ui-row", {}, this.message ? [this.message] : []);
    this.saveLabel = text(w.t("save"));
    this.saveButton = el("ui-button", { tone: "primary", icon: "save" }, [this.saveLabel], { press: () => this.submit() });
    this.required = {
      name: this.field(w.t("form.name"), w.t("form.nameHint"), this.draft.name, (v) => this.typed("name", v), 60, "name"),
      line: this.field(w.t("form.command"), w.t("form.commandHint"), this.draft.line, (v) => this.typed("line", v), undefined, "line"),
    };
    this.node = this.draw();
  }

  /** The script's name before this edit, for `save`'s `previous`. */
  get previous(): string | null {
    return this.editing?.name ?? null;
  }

  /** What the form holds now. */
  values(): Draft {
    return { ...this.draft, env: this.pairs.map((p) => [p.name, p.value]) };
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
    send(setProp(this.saveButton, "disabled", saving), setText(this.saveLabel, this.w.t(saving ? "saving" : "save")));
  }

  private submit(): void {
    const d = this.values();
    const empty = REQUIRED_KEYS.filter((k) => d[k].trim() === "");
    this.flag(empty);
    if (empty.length > 0) return this.showError(null);
    const got = saveArgs(d, this.previous, this.w);
    if (!got.ok) return this.showError(got.error);
    this.showError(null);
    this.actions.save(got.args);
  }

  /** Says at each field of `empty` that it is empty, and nothing at the other required fields. */
  private flag(empty: readonly Required[]): void {
    const records = [];
    for (const key of REQUIRED_KEYS) {
      const on = empty.includes(key);
      if (on === this.missing.has(key)) continue;
      if (on) this.missing.add(key);
      else this.missing.delete(key);
      records.push(setProp(this.required[key], "error", on ? this.w.t(REQUIRED[key]) : null));
    }
    if (records.length > 0) send(...records);
  }

  /** A required field was typed in: it no longer says it is empty once it holds something. */
  private typed(key: Required, value: string): void {
    this.draft[key] = value;
    if (value.trim() !== "" && this.missing.has(key)) this.flag([...this.missing].filter((k) => k !== key));
  }

  private field(label: string, hint: string, value: string, onInput: (v: string) => void, maxLength?: number, required?: Required): ElementNode<"ui-text-field"> {
    const error = required && this.missing.has(required) ? { error: this.w.t(REQUIRED[required]) } : {};
    return el("ui-text-field", { label, value, hint, ...error, ...(maxLength ? { maxLength } : {}) }, [], { input: ({ value: v }) => onInput(v), submit: () => this.submit() });
  }

  private envEditor(): ElementNode {
    const w = this.w;
    return el(
      "ui-kv-editor",
      {
        label: w.t("form.env"),
        entries: this.pairs,
        nameLabel: w.t("form.envName"),
        valueLabel: w.t("form.envValue"),
        addLabel: w.t("form.envAdd"),
        removeLabel: w.t("form.envRemove", { name: "{name}" }),
        removeUnnamedLabel: w.t("form.envRemoveUnnamed"),
        hint: w.t("form.envHint"),
      },
      [],
      { change: ({ entries }) => { this.pairs = entries; } },
    );
  }

  private draw(): ElementNode {
    const w = this.w;
    const editing = this.editing;
    const title = editing?.name ? w.t("form.edit", { name: editing.name }) : w.t("form.new");
    const head: Child[] = [];
    if (editing?.name && isLive(editing.run)) head.push(el("ui-page-meta", {}, [el("ui-text", { tone: "warning" }, [w.t("form.running", { name: editing.name })])]));
    if (editing?.name) {
      const items = [{ key: "delete", label: w.t("delete"), icon: "trash-2", danger: true }];
      head.push(el("ui-page-toolbar", { label: w.t("actions.form"), overflowLabel: w.t("moreActions"), items }, [], { press: () => this.actions.askDelete() }));
    }
    const d = this.draft;
    const back = this.actions.back;
    return el("ui-stack", { gap: 0 }, [
      ...(back ? [el("ui-row", { padInline: 3, padBlock: 2 }, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [w.t("back")], { press: back })])] : []),
      el("ui-page-header", { title, meta: w.t("form.note", { path: this.path }) }, head),
      // No `ui-panel` around the fields, as the mockup's card has: a panel fills its box and clips
      // what is past its edge. The scroll box is this stack's own child: only there does it take the room left.
      el("ui-scroll", { label: w.t("form.fields") }, [
        el("ui-stack", { gap: 3, pad: 3 }, [
          this.required.name,
          this.required.line,
          this.field(w.t("form.folder"), w.t("form.folderHint"), d.cwd, (v) => { d.cwd = v; }),
          el("ui-checkbox", { label: w.t("form.worktree"), detail: w.t("form.worktreeHint"), checked: d.worktree }, [], { change: ({ checked }) => { d.worktree = checked; } }),
          this.envEditor(),
        ]),
      ]),
      el("ui-divider"),
      this.messageHost,
      el("ui-row", { gap: 2, justify: "end", padInline: 3, padBlock: 2 }, [
        el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => this.actions.cancel() }),
        this.saveButton,
      ]),
    ]);
  }
}
