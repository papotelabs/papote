// The close question of the Terminal tab (wiki: Terminal plugin, The Terminal tab): "A process is
// still running in <name>. Close and stop it?", with the line "An agent opened this session." on an
// agent's session. It remembers the session asked about until the person answers.

import { el, send, setProp, setText, text, type ElementNode } from "@papote/plugin/view";
import type { Strings } from "./strings.ts";

export class CloseDialog {
  readonly node: ElementNode<"ui-dialog">;
  private readonly body = text("");
  private readonly agent = text("");
  /** The session asked about; `null` while the dialog is shut. */
  private asking: string | null = null;

  /** `confirm` closes the session the person said yes for. */
  constructor(words: Strings, confirm: (id: string) => void) {
    const yes = () => {
      const id = this.asking;
      this.end();
      if (id !== null) confirm(id);
    };
    this.node = el("ui-dialog", { open: false, title: "", size: "small" }, [
      el("ui-stack", { gap: 3 }, [
        el("ui-text", {}, [this.body]),
        el("ui-text", { tone: "neutral", size: "small" }, [this.agent]),
        el("ui-row", { gap: 2, justify: "end" }, [
          el("ui-button", { emphasis: "low" }, [words.t("cancel")], { press: () => { this.end(); } }),
          el("ui-button", { tone: "danger" }, [words.t("close.confirm")], { press: yes }),
        ]),
      ]),
    ], { close: () => { this.end(); } });
  }

  /** Opens the dialog about `id`. */
  ask(id: string, question: { title: string; text: string; agent: boolean }, agentLine: string): void {
    this.asking = id;
    send(setProp(this.node, "title", question.title), setText(this.body, question.text), setText(this.agent, question.agent ? agentLine : ""), setProp(this.node, "open", true));
  }

  end(): void {
    this.asking = null;
    send(setProp(this.node, "open", false));
  }
}
