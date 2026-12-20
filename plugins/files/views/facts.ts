// The frame both previews share (imagePreview.ts, pdfPreview.ts): a line of facts above the
// shown node ("PNG image · 1440 × 900 · 172 kB"), a warning line under it when the file could not
// be shown. The facts are refilled alone (the words changed, the file changed, the node loaded),
// the shown node kept, so the shell does not fetch it again.

import { el, insert, remove, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { edged } from "./box.ts";

/** What the facts line says now. */
export interface Facts {
  line: string;
  /** The warning under it; null while none. */
  problem: string | null;
}

/** The facts line above `shown`: built once, refilled by `records`. */
export class FactsFrame {
  readonly node: ElementNode<"ui-stack">;
  /** The facts' box: built with its line, which is replaced alone. */
  private readonly box: ElementNode<"ui-stack">;
  private readonly facts: () => Facts;

  constructor(shown: ElementNode, facts: () => Facts) {
    this.facts = facts;
    this.box = el("ui-stack", { gap: 0 }, [this.line()]);
    this.node = el("ui-stack", { gap: 0 }, [this.box, shown]);
  }

  /** The facts line replaced by what `facts` says now. */
  records(): MutationRecord[] {
    return [remove(this.box, 0), insert(this.box, 0, this.line())];
  }

  private line(): ElementNode {
    const { line, problem } = this.facts();
    const failed = problem === null ? [] : [el("ui-text", { tone: "warning" }, [problem])];
    return edged(el("ui-stack", { gap: 1 }, [el("ui-text", { emphasis: "low" }, [line]), ...failed]));
  }
}
