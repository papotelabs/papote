// **New script** and **Edit** (wiki: Runner plugin, Scripts; the mockup's page `script-form`): a
// form of a script's fields, the name, the command line, the folder relative to the workspace, the
// environment additions as name and value pairs, and whether an agent runs it in its own folder
// (a Git worktree, the `worktree` mark). Save writes it through the
// backend's `save`, which records it as the person's: what is saved here can start at once.
//
// The fields belong to the shell (it shows what the person types): the form keeps their values
// from `input` and is built once, so the tab's reads of the list never redraw it. Only the
// variables, the message and the Save button change, each in a place of its own.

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
  private message: ElementNode | null = null;

  /** `start`: what the fields hold, the draft of `editing` by default. */
  constructor(editing: Entry | null, path: string, w: Strings, actions: FormActions, start: Draft = draftOf(editing)) {
    this.editing = editing;
    this.path = path;
    this.w = w;
    this.actions = actions;
    this.draft = { ...start, env: start.env.map(([n, v]) => [n, v]) };
    this.pairs = this.draft.env.map(([name, value]) => ({ name, value }));
    this.messageHost = el("ui-stack", { gap: 0 }, []);
    this.saveLabel = text(w.t("save"));
    this.saveButton = el("ui-button", { tone: "primary", icon: "save" }, [this.saveLabel], { press: () => this.submit() });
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
    this.message = error === null ? null : el("ui-panel", { tone: "danger" }, [el("ui-text", { size: "small" }, [error])]);
    if (this.message) records.push(insert(this.messageHost, 0, this.message));
    if (records.length > 0) send(...records);
  }

  /** Save is pressed and waits for the backend, or is free again. */
  setSaving(saving: boolean): void {
    send(setProp(this.saveButton, "disabled", saving), setText(this.saveLabel, this.w.t(saving ? "saving" : "save")));
  }

  private submit(): void {
    const got = saveArgs(this.values(), this.previous, this.w);
    if (!got.ok) return this.showError(got.error);
    this.showError(null);
    this.actions.save(got.args);
  }

  private field(label: string, hint: string, value: string, onInput: (v: string) => void, maxLength?: number): ElementNode {
    return el("ui-text-field", { label, value, hint, ...(maxLength ? { maxLength } : {}) }, [], { input: ({ value: v }) => onInput(v), submit: () => this.submit() });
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
    return el("ui-stack", { gap: 0 }, [
      el("ui-page-header", { title, meta: w.t("form.note", { path: this.path }) }, head),
      // No `ui-panel` around the fields, as the mockup's card has: a panel fills its box and clips
      // what is past its edge, which cut the form off in a short window.
      el("ui-stack", { gap: 4, pad: 4 }, [
        el("ui-stack", { gap: 4 }, [
          this.field(w.t("form.name"), w.t("form.nameHint"), d.name, (v) => { d.name = v; }, 60),
          this.field(w.t("form.command"), w.t("form.commandHint"), d.line, (v) => { d.line = v; }),
          this.field(w.t("form.folder"), w.t("form.folderHint"), d.cwd, (v) => { d.cwd = v; }),
          el("ui-checkbox", { label: w.t("form.worktree"), detail: w.t("form.worktreeHint"), checked: d.worktree }, [], { change: ({ checked }) => { d.worktree = checked; } }),
          this.envEditor(),
        ]),
        this.messageHost,
        el("ui-row", { gap: 2, justify: "end" }, [
          el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => this.actions.cancel() }),
          this.saveButton,
        ]),
      ]),
    ]);
  }
}
