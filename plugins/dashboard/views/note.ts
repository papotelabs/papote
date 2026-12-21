// The Note panel (wiki: Dashboard plugin › Note; Automated notes › The panel). A manual note is
// Markdown shown rendered; **Edit text** in the frame's head swaps it to a title and a text area
// with Save and Cancel (Escape cancels), and **Automate…** to the automation form. The text is the
// panel's `config.text`, saved as any layout change, refused over the config limit.
//
// An automated note (`config.automation`) shows this computer's last output under its status line
// (views/automated.ts), with **Run now** and **Edit automation** in the head. Saving the form saves
// the panel, then approves the automation on this computer in the same press: the save is a call to
// the backend, the approval the press's one act (`approveAutomation`), of the hash the save answered
// for what it saved. A save that outlasts the press leaves the note saved and not approved, and the
// panel offers Run here. A save refused is a toast (views/failures.ts), and the editor stays open.

import { el, insert, remove, send, setProp, setText, text, toast, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { configBytes, noteText, type PanelData } from "../shared/types.ts";
import { AutomatedBody } from "./automated.ts";
import { automationFrom, automationOf, type Draft } from "./automation.ts";
import { automationForm } from "./automationForm.ts";
import { automationToast, tellSave } from "./failures.ts";
import type { PanelHost } from "./frame.ts";

/** What the person has open in the panel: nothing (the note is shown), its text, or the automation form. */
type Mode = "shown" | "text" | "form";

export class NoteBody {
  readonly node: ElementNode<"ui-stack">;
  /** The note's own buttons, for the frame's head, before the pencil. */
  readonly head: ElementNode<"ui-row">;
  private mode: Mode;
  private panel: PanelData;
  private draft = { title: "", text: "" };
  /** The automated note as shown; `null` for a manual note, and while a form is open. */
  private auto: AutomatedBody | null = null;
  /** A manual note's Edit text and Automate…, kept while the head holds them: a form disables them. */
  private manual: ElementNode<"ui-button">[] | null = null;
  private headCount: number;
  private gone = false;
  /**
   * Counts the editors opened and closed: a save or a switch to manual that ends after its editor
   * was closed (Cancel, Escape, another editor opened) leaves the panel as the person has it now.
   */
  private generation = 0;

  private readonly host: PanelHost;

  constructor(host: PanelHost, panel: PanelData, open: boolean) {
    this.host = host;
    this.panel = panel;
    this.mode = open && automationOf(panel.config) === null ? "text" : "shown";
    const body = this.build();
    const buttons = this.buttons();
    this.headCount = buttons.length;
    // Wraps with the frame's head: in a one-column panel "Running since…" and Edit automation do not fit on a line.
    this.head = el("ui-row", { gap: 1, align: "center", justify: "end", wrap: true }, buttons);
    this.node = el("ui-stack", { gap: 2, keys: ["Escape"] }, [body], { key: (k) => { if (k.name === "Escape" && this.mode !== "shown") this.open("shown"); } });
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
    this.mode = mode;
    this.generation += 1;
    send(...this.swap());
  }

  /** Whether the editor of `generation` is still the one open in a panel still shown. */
  private still(generation: number): boolean {
    return !this.gone && generation === this.generation;
  }

  /** The records that draw the body and the head's buttons again, for the mode and the panel as they are. */
  private swap(): MutationRecord[] {
    this.auto?.dispose();
    this.auto = null;
    const out = [remove(this.node, 0), insert(this.node, 0, this.build())];
    const kept = this.manual;
    if (kept && automationOf(this.panel.config) === null) {
      // The same two buttons: kept, so the one just pressed holds the keyboard's focus.
      const w = this.host.w;
      const title = this.panel.title;
      const labels = [w.t("editTextOf", { title }), w.t("automateOf", { title })];
      kept.forEach((b, i) => out.push(setProp(b, "disabled", this.mode !== "shown"), setProp(b, "label", labels[i] ?? null)));
      return out;
    }
    for (let i = this.headCount - 1; i >= 0; i -= 1) out.push(remove(this.head, i));
    const buttons = this.buttons();
    buttons.forEach((b, i) => out.push(insert(this.head, i, b)));
    this.headCount = buttons.length;
    return out;
  }

  /** The head's buttons: Run now and Edit automation on an automated note, Edit text and Automate… on a manual one. */
  private buttons(): ElementNode<"ui-button">[] {
    const w = this.host.w;
    const title = this.panel.title;
    const busy = this.mode !== "shown";
    const button = (words: "editText" | "automate" | "editAutomation", label: "editTextOf" | "automateOf" | "editAutomationOf", mode: Mode) =>
      el("ui-button", { emphasis: "low", size: "small", label: w.t(label, { title }), disabled: busy }, [w.t(words)], { press: () => this.open(mode) });
    this.manual = null;
    if (automationOf(this.panel.config) !== null) {
      const edit = button("editAutomation", "editAutomationOf", "form");
      return this.auto ? [this.auto.run, edit] : [edit];
    }
    this.manual = [button("editText", "editTextOf", "text"), button("automate", "automateOf", "form")];
    return this.manual;
  }

  private build(): ElementNode {
    const w = this.host.w;
    const automation = automationOf(this.panel.config);
    if (this.mode === "form") {
      return automationForm(w, this.panel.title, automation, {
        save: (draft) => this.saveAutomation(draft),
        cancel: () => this.open("shown"),
        manual: automation ? () => this.makeManual() : null,
      });
    }
    const body = noteText(this.panel.config);
    if (this.mode === "shown") {
      if (automation) {
        this.auto = new AutomatedBody(this.host, this.panel, automation);
        return this.auto.node;
      }
      return body.trim() === "" ? el("ui-text", { emphasis: "low" }, [w.t("noteEmpty")]) : el("ui-markdown", { text: body, wikiLinks: true, httpLinks: true });
    }
    this.draft = { title: this.panel.title, text: body };
    const max = w.bytes(this.host.data.limits.maxConfigKB * 1024);
    const size = text(w.t("noteSize", { size: w.bytes(configBytes({ text: body })), max }));
    const title = el("ui-text-field", { label: w.t("titleField"), value: this.draft.title }, [], { input: (p) => { this.draft.title = p.value; } });
    const area = el("ui-text-area", { label: w.t("textField"), value: body, rows: 8 }, [], {
      input: (p) => {
        this.draft.text = p.value;
        send(setText(size, w.t("noteSize", { size: w.bytes(configBytes({ text: p.value })), max })));
      },
      submit: () => void this.save(),
    });
    const actions = el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [
      el("ui-text", { size: "small", emphasis: "low" }, [size]),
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
