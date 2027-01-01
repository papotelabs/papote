// The Note panel (wiki: Dashboard plugin › Note; Automated notes › The panel). A manual note is
// Markdown shown rendered; the pencil in the frame's head (**Edit text**) swaps it to a title and a
// text area with Save and Cancel (Escape cancels), and **Have an agent write it…** in the panel's
// menu to the form of an agent-written note. The text is the panel's `config.text`, saved as any
// layout change, refused over the config limit; the editor says its size only from 80% of that
// limit. The head holds icon buttons only: it fits a panel one column wide. An editor closed by
// the person (Escape, Cancel, Save) while the focus is still in it gives the focus to the pencil.
//
// An automated note (`config.automation`) shows this computer's last output under its status line
// (views/automated.ts), with **Run now** and a pencil (its prompt and schedule) in the head. Saving the form saves
// the panel, then approves the automation on this computer in the same press: the save is a call to
// the backend, the approval the press's one act (`approveAutomation`), of the hash the save answered
// for what it saved. A save that outlasts the press leaves the note saved and not approved, and the
// panel offers Run here. A save refused is a toast (views/failures.ts), and the editor stays open.
//
// An editor open is kept with what it holds (views/drafts.ts, by the panel's id): the panel comes
// back with it after a tab switch or a restart, until it is saved or closed.

import { LiveText, el, insert, remove, send, setProp, toast, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { configBytes, noteText, type PanelData } from "../shared/types.ts";
import { AutomatedBody } from "./automated.ts";
import { automationFrom, automationOf, draftOf, type Draft } from "./automation.ts";
import { automationForm } from "./automationForm.ts";
import { drafts, type NoteDraft } from "./drafts.ts";
import { automationToast, tellSave } from "./failures.ts";
import type { PanelHost } from "./frame.ts";

/** What the person has open in the panel: nothing (the note is shown), its text, or the automation form. */
type Mode = "shown" | "text" | "form";

/** The share of the config limit from which the text editor says the size. */
const NEAR_LIMIT = 0.8;

export class NoteBody {
  readonly node: ElementNode<"ui-stack">;
  /** The note's own buttons, for the frame's head, before the ⋯. */
  readonly head: ElementNode<"ui-row">;
  private mode: Mode;
  private panel: PanelData;
  /** What the text editor holds. */
  private draft: NoteDraft = { title: "", text: "" };
  /** What the automation form opens with: a draft left open; `null`: the panel's own values. */
  private formDraft: Draft | null;
  /** The automated note as shown; `null` for a manual note, and while a form is open. */
  private auto: AutomatedBody | null = null;
  /** A manual note's pencil, kept while the head holds it (an editor disables it): it holds the keyboard's focus. */
  private manual: ElementNode<"ui-icon-button"> | null = null;
  private headCount: number;
  private gone = false;
  /** The keyboard's focus is in the body (an editor's field or button), as the shell last said. */
  private focused = false;
  /**
   * Counts the editors opened and closed: a save or a switch to manual that ends after its editor
   * was closed (Cancel, Escape, another editor opened) leaves the panel as the person has it now.
   */
  private generation = 0;

  private readonly host: PanelHost;

  constructor(host: PanelHost, panel: PanelData, open: boolean) {
    this.host = host;
    this.panel = panel;
    // An editor left open comes back with what it held (views/drafts.ts); a text editor only on a note still written by hand.
    const manual = automationOf(panel.config) === null;
    const { notes, automations } = drafts();
    const text = manual ? notes.get(panel.id) : undefined;
    if (!manual) notes.delete(panel.id);
    this.formDraft = automations.get(panel.id) ?? null;
    this.mode = this.formDraft ? "form" : text || (open && manual) ? "text" : "shown";
    this.draft = text ? { ...text } : { title: panel.title, text: noteText(panel.config) };
    if (this.mode === "text" && !text) notes.set(panel.id, { ...this.draft });
    const body = this.build();
    const buttons = this.buttons(false);
    this.headCount = buttons.length;
    this.head = el("ui-row", { gap: 1, align: "center", justify: "end" }, buttons);
    this.node = el("ui-stack", { gap: 2, keys: ["Escape"] }, [body], {
      key: (k) => { if (k.name === "Escape" && this.mode !== "shown") this.open("shown"); },
      focus: () => { this.focused = true; },
      blur: () => { this.focused = false; },
    });
  }

  /** Whether the panel's menu offers Have an agent write it…: on a hand-written note with no editor open. */
  canAutomate(): boolean {
    return this.mode === "shown" && automationOf(this.panel.config) === null;
  }

  /** Opens the form that has an agent write the note. */
  automate(): void {
    this.open("form");
  }

  /** The records that show `panel`; nothing while the person edits (the edit wins, wiki › Tools). */
  update(panel: PanelData): MutationRecord[] {
    const before = this.panel;
    this.panel = panel;
    if (this.mode !== "shown") return [];
    const automation = automationOf(panel.config);
    const titled = panel.title === before.title;
    if (this.auto && automation && titled) return this.auto.update(panel, automation);
    if (!this.auto && !automation && titled && noteText(before.config) === noteText(panel.config)) return [];
    return this.swap();
  }

  dispose(): void {
    this.gone = true;
    this.auto?.dispose();
  }

  private open(mode: Mode): void {
    if (this.mode === mode) return;
    // An editor the person closes while the focus is still in it: the pencil put back takes the
    // focus (a late save, once the person moved elsewhere, leaves it where it is).
    const back = this.mode !== "shown" && mode === "shown" && this.focused;
    // What held the focus is removed (a browser may not say so): the next editor says it again.
    this.focused = false;
    this.mode = mode;
    this.generation += 1;
    this.keepOpen();
    send(...this.swap(back));
  }

  /** The editor just opened is kept open with the panel's values; closed, what it held is forgotten. */
  private keepOpen(): void {
    const id = this.panel.id;
    this.formDraft = null;
    const { notes, automations } = drafts();
    notes.delete(id);
    automations.delete(id);
    if (this.mode === "text") {
      this.draft = { title: this.panel.title, text: noteText(this.panel.config) };
      notes.set(id, { ...this.draft });
    } else if (this.mode === "form") {
      automations.set(id, draftOf(this.panel.title, automationOf(this.panel.config)));
    }
  }

  /** Whether the editor of `generation` is still the one open in a panel still shown. */
  private still(generation: number): boolean {
    return !this.gone && generation === this.generation;
  }

  /**
   * The records that draw the body and the head's buttons again, for the mode and the panel as they
   * are; `focus`: the pencil is inserted again, focused (an editor closed by the person).
   */
  private swap(focus = false): MutationRecord[] {
    this.auto?.dispose();
    this.auto = null;
    const out = [remove(this.node, 0), insert(this.node, 0, this.build())];
    const kept = this.manual;
    if (!focus && kept && automationOf(this.panel.config) === null) {
      // The same pencil, kept: an update from elsewhere does not move the focus.
      out.push(setProp(kept, "disabled", this.mode !== "shown"), setProp(kept, "label", this.host.w.t("editTextOf", { title: this.panel.title })));
      return out;
    }
    for (let i = this.headCount - 1; i >= 0; i -= 1) out.push(remove(this.head, i));
    const buttons = this.buttons(focus);
    buttons.forEach((b, i) => out.push(insert(this.head, i, b)));
    this.headCount = buttons.length;
    return out;
  }

  /** The head's icon buttons: Run now and a pencil (the prompt and schedule) on an automated note, a pencil (the text) on a manual one. */
  private buttons(focus: boolean): ElementNode<"ui-icon-button">[] {
    const auto = automationOf(this.panel.config) !== null;
    const label = this.host.w.t(auto ? "editAutomationOf" : "editTextOf", { title: this.panel.title });
    const props = { icon: "pencil", size: "small", label, disabled: this.mode !== "shown", ...(focus ? { autoFocus: true } : {}) } as const;
    const edit = el("ui-icon-button", props, [], { press: () => this.open(auto ? "form" : "text") });
    this.manual = auto ? null : edit;
    return auto && this.auto ? [this.auto.run, edit] : [edit];
  }

  /** What the text editor says under the text: the size of the config Save would write, from 80% of the limit; else only that Esc cancels. */
  private sizeWords(text: string): string {
    const w = this.host.w;
    const max = this.host.data.limits.maxConfigKB * 1024;
    const bytes = configBytes({ ...this.panel.config, text });
    return bytes >= max * NEAR_LIMIT ? w.t("noteSize", { size: w.bytes(bytes), max: w.bytes(max) }) : w.t("noteEsc");
  }

  private build(): ElementNode {
    const w = this.host.w;
    const automation = automationOf(this.panel.config);
    if (this.mode === "form") {
      const id = this.panel.id;
      return automationForm(w, this.panel.title, automation, {
        save: (draft) => this.saveAutomation(draft),
        cancel: () => this.open("shown"),
        manual: automation ? () => this.makeManual() : null,
        ...(this.formDraft ? { start: this.formDraft } : {}),
        changed: (draft) => drafts().automations.set(id, { ...draft }),
        keep: `note.prompt:${id}`,
      });
    }
    const body = noteText(this.panel.config);
    if (this.mode === "shown") {
      if (automation) {
        this.auto = new AutomatedBody(this.host, this.panel, automation);
        return this.auto.node;
      }
      if (body.trim() !== "") return el("ui-markdown", { text: body, wikiLinks: true, httpLinks: true, keep: `note:${this.panel.id}` });
      return el("ui-empty", { title: w.t("noteEmpty"), icon: "file-text" }, [el("ui-button", { tone: "primary", icon: "pencil" }, [w.t("noteWrite")], { press: () => this.open("text") })]);
    }
    const typed = (): void => drafts().notes.set(this.panel.id, { ...this.draft });
    const size = new LiveText(this.sizeWords(this.draft.text));
    // Focused when the editor opens: the button pressed for it may be gone (an empty note's, the chooser's).
    const title = el("ui-text-field", { label: w.t("titleField"), value: this.draft.title, autoFocus: true }, [], { input: (p) => { this.draft.title = p.value; typed(); } });
    const area = el("ui-text-area", { label: w.t("textField"), value: this.draft.text, rows: 8, keep: `note.text:${this.panel.id}` }, [], {
      input: (p) => {
        this.draft.text = p.value;
        typed();
        const out = size.set(this.sizeWords(p.value));
        if (out.length > 0) send(...out);
      },
      submit: () => void this.save(),
    });
    const actions = el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [
      el("ui-text", { size: "small", emphasis: "low" }, [size.node]),
      el("ui-row", { gap: 2 }, [
        el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => this.open("shown") }),
        el("ui-button", { tone: "primary" }, [w.t("save")], { press: () => void this.save() }),
      ]),
    ]);
    return el("ui-stack", { gap: 2 }, [title, area, actions, el("ui-text", { size: "small", emphasis: "low" }, [w.t("noteSecret")])]);
  }

  /** The text editor's Save: a refusal is a toast, and the editor stays with its draft. */
  private async save(): Promise<void> {
    const w = this.host.w;
    // Automated since this editor opened (a form's save that ended late): its text would not be
    // shown. Nothing is saved, and the draft stays for the person to keep elsewhere.
    if (automationOf(this.panel.config) !== null) {
      tellSave(w.t("noteAutomatedSince"));
      return;
    }
    const config = { ...this.panel.config, text: this.draft.text };
    const max = this.host.data.limits.maxConfigKB;
    const bytes = configBytes(config);
    if (bytes > max * 1024) {
      tellSave(w.t("noteTooLarge", { size: w.bytes(bytes), max: w.bytes(max * 1024) }));
      return;
    }
    const title = this.draft.title.trim() || this.panel.title;
    const editor = this.generation;
    const saved = await this.host.savePanel(this.panel.id, { config, title }, "noteSaveFailed");
    if (!this.still(editor) || !saved.ok) return;
    this.panel = { ...this.panel, config, title };
    this.open("shown");
  }

  /**
   * The form's Save, within its press: checks the size, saves the panel with its automation (a
   * manual note's text leaves the config: the backend moves it to this computer's output), then
   * approves here the hash the save answered, the automation just saved. A refusal is a toast, and
   * the form stays. Ended after its form was closed, it changes nothing more of the panel.
   */
  private async saveAutomation(draft: Draft): Promise<void> {
    const w = this.host.w;
    const id = this.panel.id;
    const config: Record<string, unknown> = { ...this.panel.config, automation: automationFrom(draft) };
    if (automationOf(this.panel.config) === null) delete config.text;
    const max = this.host.data.limits.maxConfigKB * 1024;
    const bytes = configBytes(config);
    if (bytes > max) {
      tellSave(w.t("automationTooLarge", { size: w.bytes(bytes), max: w.bytes(max) }));
      return;
    }
    const editor = this.generation;
    const saved = await this.host.savePanel(id, { config, title: draft.title.trim() || this.panel.title }, "noteSaveFailed");
    if (!this.still(editor) || !saved.ok) return;
    const approved = await this.host.local.approveSaved(id, saved.hash);
    if (!this.still(editor)) return;
    // Saved, yet the press had passed: said once, and the panel offers Run here.
    if (approved === false) toast(w.t("savedNotApproved"), { id: automationToast(id), tone: "warning" });
    this.open("shown");
  }

  /** Make it a manual note: the automation leaves the config, and the backend makes this computer's last output its text. */
  private async makeManual(): Promise<void> {
    const config = { ...this.panel.config };
    delete config.automation;
    const id = this.panel.id;
    const editor = this.generation;
    const saved = await this.host.savePanel(id, { config }, "noteSaveFailed");
    if (saved.ok) this.host.local.forget(id);
    if (this.still(editor) && saved.ok) this.open("shown");
  }
}
