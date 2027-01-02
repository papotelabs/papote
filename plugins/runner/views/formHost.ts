// The Runner tab's **New script** / **Edit** form while it is open (form.ts draws it): which form,
// made again with what it holds when the layout changes, and kept with what is typed in it
// (kept.ts; the environment's names, never its values), so it comes back as left after a tab switch, a reload or a restart. The tab (tab.ts)
// says what the form acts on and when it goes; this owns the form and its kept draft.

import { ScriptForm, draftOf, type Draft } from "./form.ts";
import { keptForm } from "./kept.ts";
import { draftFromKept, keptFormOf } from "./keptModel.ts";
import { find, keyOf, type Entry, type Listing } from "./model.ts";
import type { Strings } from "./strings.ts";

export interface FormHooks {
  words(): Strings;
  compact(): boolean;
  listing(): Listing | null;
  /** The script the right side shows: an Edit form comes back on it only. */
  selected(): string | null;
  save(args: Record<string, unknown>): void;
  askDelete(entry: Entry): void;
  /** **All scripts**, above the form alone at the compact size. */
  back(): void;
  redraw(): void;
}

export class FormHost {
  /** The form open, and which one it is (a new id each time it is made). */
  open: { form: ScriptForm; id: number } | null = null;
  private count = 0;
  private readonly hooks: FormHooks;

  constructor(hooks: FormHooks) {
    this.hooks = hooks;
  }

  /** Opens the form for `editing` (null: a new script). */
  openFor(editing: Entry | null): void {
    this.open = { form: this.make(editing), id: ++this.count };
    this.keep();
    this.hooks.redraw();
  }

  /** The tree is built again: the form open is made again with what it holds and says. */
  remake(): void {
    if (this.open) this.open = { form: this.make(this.open.form.editing, this.open.form), id: ++this.count };
  }

  /** The form goes (saved, cancelled, left for another script): what it held is no longer kept. */
  close(): void {
    this.open = null;
    keptForm.clear();
  }

  /** Opens the form left open, as it was; an Edit form whose script is gone, or not the one shown, is dropped. */
  restore(): void {
    const kept = keptForm.get();
    const listing = this.hooks.listing();
    if (!kept || !listing || this.open) return;
    const editing = kept.editing === null ? null : find(listing, kept.editing);
    const shown = this.hooks.selected();
    if (editing === undefined || (editing && (shown === null || keyOf(shown) !== keyOf(kept.editing ?? "")))) {
      keptForm.clear();
      return;
    }
    // The environment's values were never kept: an Edit form takes them again from the saved script.
    this.open = { form: this.make(editing, draftFromKept(kept, editing ? draftOf(editing).env : [])), id: ++this.count };
  }

  /** Keeps the form open and what it holds. */
  private keep(): void {
    const open = this.open;
    if (open) keptForm.set(keptFormOf(open.form.editing?.name ?? null, open.form.values()));
  }

  /** A form for `editing`, holding what `from` holds: the form it replaces, or the kept values. */
  private make(editing: Entry | null, from?: ScriptForm | Draft): ScriptForm {
    const h = this.hooks;
    const listing = h.listing();
    // At the compact size the form is shown alone: it leads back to the list, when there is one.
    const back = h.compact() && listing?.scripts.length ? { back: () => h.back() } : {};
    return new ScriptForm(editing, listing?.path ?? "", h.words(), {
      save: (args) => h.save(args),
      cancel: () => {
        this.close();
        h.redraw();
      },
      askDelete: () => editing && h.askDelete(editing),
      changed: () => this.keep(),
      ...back,
    }, from);
  }
}
