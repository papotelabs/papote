// The Note panel (wiki: Dashboard plugin › Note): Markdown shown rendered; **Edit text** in the
// frame's head swaps it to a title and a text area with Save and Cancel (Escape cancels). The text
// is the panel's `config.text`, saved as any layout change, refused over the config limit.

import { el, insert, remove, send, setProp, setText, text, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { configBytes, noteText, type PanelData } from "../shared/types.ts";
import type { PanelHost } from "./frame.ts";

export class NoteBody {
  readonly node: ElementNode<"ui-stack">;
  private editing = false;
  private panel: PanelData;
  private draft = { title: "", text: "" };
  private gone = false;

  private readonly host: PanelHost;
  private readonly editButton: ElementNode<"ui-button">;

  constructor(host: PanelHost, panel: PanelData, editButton: ElementNode<"ui-button">, open: boolean) {
    this.host = host;
    this.editButton = editButton;
    this.panel = panel;
    this.editing = open;
    // Not sent yet: its props travel with the frame's first insert.
    editButton.props.disabled = open;
    this.node = el("ui-stack", { gap: 2, keys: ["Escape"] }, [this.build()], { key: (k) => { if (k.name === "Escape" && this.editing) this.cancel(); } });
  }

  /** The records that show `panel`; nothing while the person edits (the edit wins, wiki › Tools). */
  update(panel: PanelData): MutationRecord[] {
    const before = this.panel;
    this.panel = panel;
    if (this.editing || noteText(before.config) === noteText(panel.config)) return [];
    return this.swap();
  }

  dispose(): void {
    this.gone = true;
  }

  edit(): void {
    if (this.editing) return;
    this.editing = true;
    send(...this.swap());
  }

  private cancel(): void {
    this.editing = false;
    send(...this.swap());
  }

  private swap(): MutationRecord[] {
    return [remove(this.node, 0), insert(this.node, 0, this.build()), setProp(this.editButton, "disabled", this.editing)];
  }

  private build(): ElementNode {
    const w = this.host.w;
    const body = noteText(this.panel.config);
    if (!this.editing) {
      return body.trim() === "" ? el("ui-text", { emphasis: "low" }, [w.t("noteEmpty")]) : el("ui-markdown", { text: body });
    }
    this.draft = { title: this.panel.title, text: body };
    const max = w.bytes(this.host.data.limits.maxConfigKB * 1024);
    const size = text(w.t("noteSize", { size: w.bytes(configBytes({ text: body })), max }));
    const error = text("");
    const errorLine = el("ui-text", { tone: "danger" }, [error]);
    const title = el("ui-text-field", { label: w.t("titleField"), value: this.draft.title }, [], { input: (p) => { this.draft.title = p.value; } });
    const area = el("ui-text-area", { label: w.t("textField"), value: body, rows: 8 }, [], {
      input: (p) => {
        this.draft.text = p.value;
        send(setText(size, w.t("noteSize", { size: w.bytes(configBytes({ text: p.value })), max })));
      },
      submit: () => void this.save(error),
    });
    const actions = el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [
      el("ui-text", { size: "small", emphasis: "low" }, [size]),
      el("ui-row", { gap: 2 }, [
        el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => this.cancel() }),
        el("ui-button", { tone: "primary" }, [w.t("save")], { press: () => void this.save(error) }),
      ]),
    ]);
    return el("ui-stack", { gap: 2 }, [title, area, errorLine, actions, el("ui-text", { size: "small", emphasis: "low" }, [w.t("noteSecret")])]);
  }

  private async save(error: ReturnType<typeof text>): Promise<void> {
    const w = this.host.w;
    const config = { ...this.panel.config, text: this.draft.text };
    const max = this.host.data.limits.maxConfigKB;
    const bytes = configBytes(config);
    if (bytes > max * 1024) {
      send(setText(error, w.t("noteTooLarge", { size: w.bytes(bytes), max: w.bytes(max * 1024) })));
      return;
    }
    const title = this.draft.title.trim() || this.panel.title;
    const why = await this.host.savePanel(this.panel.id, { config, title });
    if (this.gone) return;
    if (why !== null) {
      send(setText(error, why));
      return;
    }
    this.editing = false;
    this.panel = { ...this.panel, config, title };
    send(...this.swap());
  }
}
