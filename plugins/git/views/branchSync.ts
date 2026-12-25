// Fetch, Pull and Push, last in the branch selector's dropdown (branchView.ts): one row of three
// buttons, then when the remote was last fetched and why a button is off. Which of Pull and Push
// can run is branchQuick.ts's (`syncButtons`). The buttons are made once per opening of the
// dropdown and kept: a press turns them off while git works, and a button drawn again would lose
// the focus the person pressed it with (and Escape with it). A disabled button shows no tooltip to
// the pointer, so its reason is also a line under the row.

import { el, refill, send, setProp, setText, text, type ElementNode, type MutationRecord, type WireText } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import { fetchNote, fetchRemote } from "./branchModel.ts";
import { small } from "./branchPanels.ts";
import { syncButtons, type Sync } from "./branchQuick.ts";
import type { Words } from "./strings.ts";

/** What the three do: the writes of the chip's menu and quick buttons. */
export interface SyncActs {
  fetch(): void;
  /** Fast-forward only, as the quick button. */
  pull(): void;
  push(publish: boolean): void;
}

/** One of Pull and Push as drawn: its button, its words and its tooltip. */
interface Drawn {
  button: ElementNode<"ui-button">;
  words: WireText;
  tip: ElementNode<"ui-tooltip">;
}

interface Parts {
  fetch: ElementNode<"ui-button">;
  fetchWords: WireText;
  pull: Drawn;
  push: Drawn;
  notes: ElementNode<"ui-stack">;
  noted: number;
}

export class SyncBar {
  readonly box: ElementNode<"ui-stack"> = el("ui-stack", { gap: 1 });
  private parts: Parts | null = null;
  /** What Pull and Push are now: a press does what the button said when it was pressed. */
  private now: [Sync, Sync] | null = null;
  private readonly acts: SyncActs;

  constructor(acts: SyncActs) {
    this.acts = acts;
  }

  /** `b` null: the dropdown is closed, or no list was read; `working`: a write under way. */
  draw(w: Words, b: BranchesOk | null, working: "write" | "fetch" | null): void {
    if (!b) {
      if (this.parts) send(...refill(this.box, 2, []));
      this.parts = null;
      this.now = null;
      return;
    }
    const sync = syncButtons(w, b, working === null);
    this.now = sync;
    const parts = this.parts ?? this.build();
    const remote = fetchRemote(b);
    // Fetch stays on while an operation is in progress: it moves no branch of this folder.
    const note = working === "fetch" ? w.t("br.fetching", { remote: remote?.name ?? "" }) : fetchNote(w, b, Date.now());
    const whys = [...new Set(sync.map((s) => s.why).filter((why): why is string => why !== null))];
    const lines = [note, ...whys].map((line) => small(line));
    send(
      setText(parts.fetchWords, w.t("fetch")),
      setProp(parts.fetch, "disabled", working !== null || remote === null),
      ...face(parts.pull, sync[0]),
      ...face(parts.push, sync[1]),
      ...refill(parts.notes, parts.noted, lines),
    );
    parts.noted = lines.length;
  }

  private press(which: 0 | 1): void {
    const s = this.now?.[which];
    if (!s || s.why !== null) return;
    if (s.kind === "pull") this.acts.pull();
    else this.acts.push(s.kind === "publish");
  }

  private build(): Parts {
    const drawn = (which: 0 | 1, icon: string): Drawn => {
      const words = text("");
      const button = el("ui-button", { emphasis: "low", icon, disabled: true }, [words], { press: () => this.press(which) });
      return { button, words, tip: el("ui-tooltip", { for: button.id, text: "" }) };
    };
    const fetchWords = text("");
    const fetch = el("ui-button", { emphasis: "low", icon: "refresh-cw", disabled: true }, [fetchWords], { press: () => this.acts.fetch() });
    const pull = drawn(0, "arrow-down");
    const push = drawn(1, "arrow-up");
    const notes: ElementNode<"ui-stack"> = el("ui-stack", { gap: 1 });
    const row = el("ui-row", { gap: 1, align: "center", wrap: true }, [fetch, pull.button, pull.tip, push.button, push.tip]);
    send(...refill(this.box, 0, [row, notes]));
    this.parts = { fetch, fetchWords, pull, push, notes, noted: 0 };
    return this.parts;
  }
}

/** A button as `s` says: its words, on or off, and the sentence of its name and tooltip (why it is off, when it is). */
function face(drawn: Drawn, s: Sync): MutationRecord[] {
  return [
    setText(drawn.words, s.text),
    setProp(drawn.button, "disabled", s.why !== null),
    setProp(drawn.button, "label", s.label),
    setProp(drawn.tip, "text", s.label ?? s.why ?? s.text),
  ];
}
