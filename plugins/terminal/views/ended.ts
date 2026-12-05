// What the Terminal tab draws for an ended session (wiki: Terminal plugin, What happens to a
// session; step 18 part 3a): in place of the screen, a panel for a tab restored after a server
// restart (no screen to show: its output is gone), and above the screen, a line for a session
// whose program exited (its last screen stays readable). Both offer Restart and Close. An agent's
// session gets them too: its Restart starts a session of the person's (step 20b).

import { el, insert, remove, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { nameOf, type Profile, type Session } from "./model.ts";
import type { Strings } from "./strings.ts";

/** What the buttons do, for the session drawn. */
export interface EndedActions {
  restart: () => void;
  close: () => void;
}

function buttons(words: Strings, actions: EndedActions): ElementNode<"ui-row"> {
  return el("ui-row", { gap: 2 }, [
    el("ui-button", { tone: "primary", icon: "rotate-ccw" }, [words.t("restart")], { press: actions.restart }),
    el("ui-button", { emphasis: "low", icon: "x" }, [words.t("close")], { press: actions.close }),
  ]);
}

/** The screen of a restored tab: why there is nothing to show, Restart (primary) and Close. */
export function restoredPanel(session: Session, profiles: readonly Profile[], words: Strings, actions: EndedActions): ElementNode<"ui-empty"> {
  const name = nameOf(session, profiles);
  return el("ui-empty", { icon: "terminal", title: words.t("ended.title", { name }), text: words.t("ended.restarted") }, [buttons(words, actions)]);
}

/**
 * The place above the screen for {@link exitedLine}: it holds the line of the session shown when
 * its program exited and it can be restarted, else nothing, and is redrawn only when that changes.
 */
export class ExitLine {
  readonly node = el("ui-stack", {}, []);
  /** What it shows, as a key (session, code, name); "" for nothing. */
  private key = "";

  /** The records that make it show `session`'s line, or none. `actions` are for that session. */
  records(session: Session | undefined, profiles: readonly Profile[], words: Strings, actions: (id: string) => EndedActions): MutationRecord[] {
    const show = session !== undefined && session.state === "ended" && !session.restored;
    const key = show ? `${session.id}:${String(session.exitCode)}:${nameOf(session, profiles)}` : "";
    if (key === this.key) return [];
    const out: MutationRecord[] = this.key === "" ? [] : [remove(this.node, 0)];
    this.key = key;
    if (show) out.push(insert(this.node, 0, exitedLine(session, profiles, words, actions(session.id))));
    return out;
  }
}

/** The line above the last screen of a session whose program exited: its code, Restart and Close. */
export function exitedLine(session: Session, profiles: readonly Profile[], words: Strings, actions: EndedActions): ElementNode<"ui-row"> {
  const name = nameOf(session, profiles);
  // The code as written: an exit code is an identifier, not a quantity.
  const said = session.exitCode === null ? words.t("exited.noCode", { name }) : words.t("exited.code", { name, code: String(session.exitCode) });
  return el("ui-row", { gap: 2, align: "center", justify: "between", padInline: 2, wrap: true }, [
    el("ui-text", { tone: "neutral", size: "small" }, [said]),
    el("ui-row", { gap: 2 }, [
      el("ui-button", { tone: "primary", size: "small", icon: "rotate-ccw" }, [words.t("restart")], { press: actions.restart }),
      el("ui-button", { emphasis: "low", size: "small", icon: "x" }, [words.t("close")], { press: actions.close }),
    ]),
  ]);
}
