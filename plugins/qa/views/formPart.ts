// The scenario form as the tab holds it: open for New scenario or Edit, saved through the backend
// (its refusal stays in the form), and kept as a draft while it is open (keptUi.ts): it comes back
// with what was typed after a tab switch or a restart, and is forgotten once saved, cancelled or
// left for something else, or once the scenario it edits is gone.

import { call, reason } from "@papote/plugin/view";
import type { ScenarioInput, ScenarioRow } from "../shared/types.ts";
import { keptForm } from "./keptUi.ts";
import { ScriptNames } from "./runnerScripts.ts";
import { ScenarioForm, draftOf, type Draft } from "./scenarioForm.ts";
import type { Strings } from "./strings.ts";

/** What the form needs of the tab. */
export interface FormHost {
  strings(): Strings;
  compact(): boolean;
  scenarios(): readonly ScenarioRow[];
  /** The folders the Folder field offers. */
  folders(): string[];
  /** Back, above the form shown alone: the list. */
  back(): void;
  /** The form was saved as scenario `id` (it is closed already, unless another one replaced it meanwhile). */
  saved(id: string | null, closed: boolean): Promise<void>;
  render(): void;
}

export class FormPart {
  /** The form open, numbered so each one draws anew. */
  open: { form: ScenarioForm; id: number } | null = null;
  private count = 0;
  /** The Runner's scripts the form offers, read again each time it opens. */
  private readonly scripts = new ScriptNames();
  private readonly host: FormHost;

  constructor(host: FormHost) {
    this.host = host;
  }

  /** Opens the form for `editing`, or a new scenario in folder `dir`, and draws. */
  openFor(editing: ScenarioRow | null, dir = ""): void {
    const values = draftOf(editing, dir);
    keptForm.set({ editing: editing?.id ?? null, values });
    this.show(editing, values);
    this.host.render();
  }

  /** The form closes: what it held is no longer kept. */
  close(): void {
    this.open = null;
    keptForm.clear();
  }

  /** The form left open comes back with what was typed, unless the scenario it edits is gone. Does not draw. */
  restore(): void {
    const left = keptForm.get();
    if (left === null || this.open !== null) return;
    const editing = left.editing === null ? null : this.host.scenarios().find((x) => x.id === left.editing);
    if (editing === undefined) keptForm.clear();
    else this.show(editing, left.values);
  }

  /** The scenario edited is gone: the form closes. */
  forgetGone(): void {
    const edited = this.open?.form.editing;
    if (edited && !this.host.scenarios().some((x) => x.id === edited.id)) this.close();
  }

  /** Makes the form again with what it holds (the layout changed). */
  rebuild(): void {
    if (this.open) this.open = { form: this.make(this.open.form.editing, this.open.form), id: ++this.count };
  }

  private show(editing: ScenarioRow | null, values: Draft): void {
    this.open = { form: this.make(editing, values), id: ++this.count };
    this.scripts.read((names) => this.open?.form.setScripts(names));
  }

  /** A form holding `start`: a draft, or the form it replaces. Alone at the compact size, it leads back to the list when there is one. */
  private make(editing: ScenarioRow | null, start: Draft | ScenarioForm): ScenarioForm {
    const back = this.host.compact() && this.host.scenarios().length > 0 ? { back: () => this.host.back() } : {};
    const actions = {
      save: (input: ScenarioInput) => void this.save(input),
      cancel: () => { this.close(); this.host.render(); },
      changed: (values: Draft) => keptForm.set({ editing: editing?.id ?? null, values }),
      ...back,
    };
    return new ScenarioForm(editing, this.host.strings(), actions, start, this.host.folders(), this.scripts.names);
  }

  /** Saves through the backend; its refusal stays in the form. */
  private async save(input: ScenarioInput): Promise<void> {
    const open = this.open;
    if (!open) return;
    open.form.setSaving(true);
    try {
      const saved = await call<{ id?: unknown }>("saveScenario", { ...input });
      const id = typeof saved?.id === "string" ? saved.id : (input.id ?? null);
      const closed = this.open === open;
      if (closed) this.close();
      await this.host.saved(id, closed);
    } catch (error) {
      if (this.open === open) {
        open.form.setSaving(false);
        open.form.showError(this.host.strings().t("saveFailed", { reason: reason(error) }));
      }
    }
  }
}
