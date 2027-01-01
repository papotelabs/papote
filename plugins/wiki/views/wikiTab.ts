// The Wiki tab's acts (wiki: Wiki plugin › The tab): New page, a page's Settings, Add source and the
// removal of one, the deletes (of a page, of an unlisted page), the adoption of an unlisted page, and
// Edit in Files; what the tab shows and how is WikiView's (views/wikiView.ts). A value typed that
// will not do is said under its field, and a write a dialog asked for that the backend refused is
// the dialog's error, the dialog staying open with what was typed (views/forms.ts); any other
// refusal is a toast (views/failures.ts). A write that worked says so in one short success toast.

import { folderPath, navigate } from "@papote/plugin/view";
import type { DocSummary, Source } from "../shared/types.ts";
import type { Outcome } from "./data.ts";
import { TOAST, succeeded, tell, writing } from "./failures.ts";
import { emptySource, settingsForm, sourceOf, sourceProblem, type FormStatus } from "./forms.ts";
import { nameTaken, pagePath, sameSource, sourceName } from "./model.ts";
import { nameLength, rustTrim, shortName } from "./names.ts";
import { openAsText } from "./pageView.ts";
import { WikiView } from "./wikiView.ts";

/** The longest page name the backend accepts (`Doc::MAX_NAME_LENGTH`). */
const MAX_NAME_LENGTH = 200;

export class WikiTab extends WikiView {
  /** What to do about `name` for it to be a page's (`except`: the page that has it already); null when it will do. */
  private nameProblem(name: string, except?: string): string | null {
    if (rustTrim(name) === "") return this.w.t("nameRequired");
    if (nameLength(name) > MAX_NAME_LENGTH) return this.w.t("nameTooLong", { max: String(MAX_NAME_LENGTH) });
    const taken = nameTaken(this.docs(), name, except);
    return taken ? this.w.t("nameTaken", { name: shortName(taken.name) }) : null;
  }

  /**
   * Runs the write a dialog asked for: `busy` while it runs (a second submit does nothing), and its
   * refusal as the dialog's error with the backend's words as the cause, or in the toast `id` when
   * the dialog was closed meanwhile. Answers the value, or null.
   */
  private async submitting<T>(id: string, form: FormStatus, write: () => Promise<Outcome<T>>, refused: (reason: string) => string): Promise<T | null> {
    form.busy = true;
    form.failure = null;
    this.render();
    const done = await write();
    form.busy = false;
    if (done.ok) return done.value;
    const text = refused(done.reason);
    if (form === this.newForm || form === this.settings || form === this.source) {
      form.failure = { text, cause: done.reason };
      this.render();
    } else tell(this.w, id, text);
    return null;
  }

  protected async submitNew(): Promise<void> {
    const form = this.newForm;
    if (!form || form.busy) return;
    const w = this.w;
    const problem = this.nameProblem(form.name);
    if (problem !== null) {
      form.errors = { name: problem };
      return this.render();
    }
    const name = shortName(rustTrim(form.name));
    const created = await this.submitting(TOAST.newPage, form, () => this.backend.create({ name: form.name, dir: form.dir, description: form.description }), (reason) => w.t("createFailed", { name, reason }));
    if (created === null) return;
    if (this.newForm === form) this.newForm = null;
    this.keepForm();
    succeeded(TOAST.newPage, w.t("created"));
    // The new page opens, to be written.
    navigate({ path: pagePath(created.id) });
    await this.load();
  }

  openSettings(id: string): void {
    const doc = this.docs().find((d) => d.id === id);
    if (!doc) return;
    this.settings = settingsForm(doc);
    this.keepForm();
    this.render();
  }

  protected async saveSettings(): Promise<void> {
    const form = this.settings;
    if (!form || form.busy) return;
    const w = this.w;
    const problem = this.nameProblem(form.name, form.id);
    if (problem !== null) {
      form.errors = { name: problem };
      return this.render();
    }
    const shown = shortName(form.original);
    const saved = await this.submitting(TOAST.settings, form, () => this.backend.update(form.id, { name: form.name, description: form.description, dir: form.dir }), (reason) => w.t("saveFailed", { name: shown, reason }));
    if (saved === null) return;
    if (this.settings === form) this.settings = null;
    this.keepForm();
    succeeded(TOAST.settings, w.t("saved"));
    if (this.route.kind === "page") navigate({ path: pagePath(form.id), replace: true });
    await this.load();
  }

  askDelete(id: string | null): void {
    if (this.deleting) return;
    this.confirming = id;
    this.render();
  }

  /** Runs a delete confirmed: its dialog busy meanwhile, then closed, the outcome in a toast. */
  private async deleteConfirmed(id: string, remove: () => Promise<Outcome<unknown>>, done: string, refused: (reason: string) => string): Promise<boolean> {
    if (this.deleting) return false;
    this.deleting = true;
    this.render();
    const removed = await remove();
    this.deleting = false;
    this.confirming = null;
    this.confirmingOrphan = null;
    if (removed.ok) succeeded(id, done);
    else tell(this.w, id, refused(removed.reason));
    return removed.ok;
  }

  async confirmDelete(id: string): Promise<void> {
    const w = this.w;
    const doc = this.docs().find((d) => d.id === id);
    const name = shortName(doc?.name ?? id);
    const removed = await this.deleteConfirmed(TOAST.remove, () => this.backend.remove(id), w.t("deleted", { name }), (reason) => w.t("deleteFailed", { name, reason }));
    if (removed && this.route.kind === "page") navigate({ path: folderPath(doc?.dir ?? "") });
    await this.load();
  }

  async adopt(path: string): Promise<void> {
    const w = this.w;
    const telling = writing(TOAST.adopt, w.t("adopting", { path }));
    const adopted = await this.backend.adopt(path);
    if (adopted.ok) telling.done(w.t("adopted", { name: shortName(adopted.value.name) }));
    else telling.failed(w.t("adoptFailed", { path, reason: adopted.reason }));
    await this.load();
  }

  askDeleteOrphan(path: string | null): void {
    if (this.deleting) return;
    this.confirmingOrphan = path;
    this.render();
  }

  async confirmDeleteOrphan(path: string): Promise<void> {
    const w = this.w;
    const name = shortName(path);
    await this.deleteConfirmed(TOAST.removeUnlisted, () => this.backend.deleteOrphan(path), w.t("orphanDeleted", { path: name }), (reason) => w.t("deleteFailed", { name, reason }));
    await this.load();
  }

  /**
   * Opens the page's file in Files as Text. Files opens only a file that is there, and a page the
   * index lists may have none yet: an update that changes nothing makes its file, empty, first.
   */
  async editInFiles(doc: DocSummary): Promise<void> {
    if (!doc.written) {
      const made = await this.backend.update(doc.id, {});
      if (!made.ok) return tell(this.w, TOAST.write, this.w.t("writeFailed", { name: shortName(doc.name), reason: made.reason }));
    }
    openAsText(doc);
  }

  addSource(): void {
    this.source = emptySource();
    this.keepForm();
    this.render();
  }

  /**
   * Saves the sources of the page `id` as `change` makes them. `update` replaces the whole list, so
   * it is built from a fresh read rather than the copy read when the page opened, which misses what
   * an agent added since.
   */
  private async changeSources(id: string, change: (sources: Source[]) => Source[]): Promise<Outcome<unknown>> {
    const fresh = await this.backend.get(id);
    return fresh.ok ? this.backend.update(id, { sources: change(fresh.value.sources) }) : fresh;
  }

  protected async saveSource(): Promise<void> {
    const form = this.source;
    const record = this.opened?.record;
    if (!form || !record || form.busy) return;
    const w = this.w;
    const problem = sourceProblem(w, form);
    if (problem !== null) {
      form.errors = { [problem.field]: problem.error };
      return this.render();
    }
    const added = sourceOf(form);
    const saved = await this.submitting(TOAST.sources, form, () => this.changeSources(record.id, (sources) => [...sources, added]), (reason) => w.t("sourceAddFailed", { reason }));
    if (saved === null) return;
    if (this.source === form) this.source = null;
    this.keepForm();
    this.setSourcesOpen(record.id, true);
    succeeded(TOAST.sources, w.t("sourceAdded"));
    await this.load();
  }

  /** Removes the source shown at `index`: found by what it is in a fresh read, so one added meanwhile stays. */
  async removeSource(index: number): Promise<void> {
    const record = this.opened?.record;
    const removed = record?.sources[index];
    if (!record || !removed) return;
    const w = this.w;
    const telling = writing(TOAST.sources, w.t("savingSources", { name: shortName(record.name) }));
    const saved = await this.changeSources(record.id, (sources) => sources.filter((s) => !sameSource(s, removed)));
    if (saved.ok) telling.done(w.t("sourceRemoved"));
    else telling.failed(w.t("sourceRemoveFailed", { name: sourceName(removed, 40), reason: saved.reason }));
    await this.load();
  }
}
