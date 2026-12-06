// **New script** and **Edit** (wiki: Runner plugin, Scripts; the mockup's page `script-form`): a
// form of a script's four fields, the name, the command line, the folder relative to the
// workspace and the environment additions as name and value pairs. Save writes it through the
// backend's `save`, which records it as the person's: what is saved here can start at once.
//
// The fields belong to the shell (it shows what the person types): the form keeps their values
// from `input` and is built once, so the tab's reads of the list never redraw it. Only the
// variables, the message and the Save button change, each in a place of its own.

import { el, insert, remove, send, setProp, setText, text, type Child, type ElementNode, type WireText } from "@papote/plugin/view";
import { isLive, type Entry, type EnvVar } from "./model.ts";
import type { Strings } from "./strings.ts";

/** What the form starts with. */
export interface Draft {
  name: string;
  line: string;
  cwd: string;
  env: EnvVar[];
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
  if (previous !== null) args.previous = previous;
  return { ok: true, args };
}

/** The form's start for a new script, or for editing `entry`. */
export function draftOf(entry: Entry | null): Draft {
  if (!entry) return { name: "", line: "", cwd: "", env: [] };
  const from = entry.valid ? entry : entry.draft;
  return { name: entry.name ?? "", line: from.line, cwd: from.cwd ?? "", env: from.env.map(([n, v]) => [n, v]) };
}

export interface FormActions {
  save(args: Record<string, unknown>): void;
  cancel(): void;
  askDelete(): void;
}

interface Pair {
  name: string;
  value: string;
}

export class ScriptForm {
  readonly node: ElementNode;
  /** The script edited, null for a new one. */
  readonly editing: Entry | null;
  private readonly path: string;
  private readonly w: Strings;
  private readonly actions: FormActions;
  private readonly draft: Draft;
  private readonly pairs: Pair[];
  private readonly envHost: ElementNode;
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
    this.envHost = el("ui-stack", { gap: 2 }, [this.drawPairs()]);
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
    return el("ui-stack", { gap: 1 }, [
      el("ui-text-field", { label, value, ...(maxLength ? { maxLength } : {}) }, [], { input: ({ value: v }) => onInput(v), submit: () => this.submit() }),
      el("ui-text", { size: "small", emphasis: "low" }, [hint]),
    ]);
  }

  private drawPairs(): ElementNode {
    const w = this.w;
    return el("ui-stack", { gap: 2 }, this.pairs.map((p) =>
      el("ui-row", { gap: 2, align: "end" }, [
        el("ui-text-field", { label: w.t("form.envName"), labelHidden: true, placeholder: w.t("form.envName"), value: p.name }, [], { input: ({ value }) => { p.name = value; } }),
        el("ui-text-field", { label: w.t("form.envValue"), labelHidden: true, placeholder: w.t("form.envValue"), value: p.value }, [], { input: ({ value }) => { p.value = value; } }),
        el("ui-icon-button", { icon: "x", size: "small", label: p.name.trim() ? w.t("form.envRemove", { name: p.name.trim() }) : w.t("form.envRemoveUnnamed") }, [], { press: () => this.removePair(p) }),
      ]),
    ));
  }

  private redrawPairs(): void {
    send(remove(this.envHost, 0), insert(this.envHost, 0, this.drawPairs()));
  }

  private removePair(p: Pair): void {
    const i = this.pairs.indexOf(p);
    if (i >= 0) this.pairs.splice(i, 1);
    this.redrawPairs();
  }

  private draw(): ElementNode {
    const w = this.w;
    const editing = this.editing;
    const title = editing?.name ? w.t("form.edit", { name: editing.name }) : w.t("form.new");
    const headRow: Child[] = [el("ui-heading", { level: 2 }, [title])];
    if (editing?.name) {
      headRow.push(el("ui-button", { size: "small", emphasis: "low", tone: "danger", icon: "trash-2" }, [w.t("delete")], { press: () => this.actions.askDelete() }));
    }
    const notes: Child[] = [el("ui-text", { size: "small", emphasis: "low" }, [w.t("form.note", { path: this.path })])];
    if (editing?.name && isLive(editing.run)) notes.push(el("ui-text", { size: "small", tone: "warning" }, [w.t("form.running", { name: editing.name })]));
    const d = this.draft;
    return el("ui-stack", { gap: 4, pad: 4 }, [
      el("ui-stack", { gap: 1 }, [el("ui-row", { justify: "between", align: "center", wrap: true, gap: 2 }, headRow), ...notes]),
      // No `ui-panel` around the fields, as the mockup's card has: a panel fills its box and clips
      // what is past its edge, which cut the form off in a short window.
      el("ui-stack", { gap: 4 }, [
        this.field(w.t("form.name"), w.t("form.nameHint"), d.name, (v) => { d.name = v; }, 60),
        this.field(w.t("form.command"), w.t("form.commandHint"), d.line, (v) => { d.line = v; }),
        this.field(w.t("form.folder"), w.t("form.folderHint"), d.cwd, (v) => { d.cwd = v; }),
        el("ui-stack", { gap: 2 }, [
          el("ui-text", { emphasis: "high" }, [w.t("form.env")]),
          this.envHost,
          el("ui-row", {}, [el("ui-button", { size: "small", emphasis: "low", icon: "plus" }, [w.t("form.envAdd")], { press: () => { this.pairs.push({ name: "", value: "" }); this.redrawPairs(); } })]),
          el("ui-text", { size: "small", emphasis: "low" }, [w.t("form.envHint")]),
        ]),
      ]),
      this.messageHost,
      el("ui-row", { gap: 2, justify: "end" }, [
        el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => this.actions.cancel() }),
        this.saveButton,
      ]),
    ]);
  }
}
