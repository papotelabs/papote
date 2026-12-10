// A `notify`'s button, followed the same way wherever it is pressed: the `notification` card, the
// bell's entry and its toast. An in-app link opens, keeping the open conversation; a plugin's
// `shell.command` runs only if a plugin of the workspace offers it now with its `when` holding
// (the palette's path); an app action (Rebuild and restart) asks the dev loop's controller, and
// is greyed with where to restart instead when the loop is not active (a browser); anything else is
// refused with why. Recording the press (`card.answer`) is the caller's, through `followNotify`.

import type { NotifyAction } from "@bindings/NotifyAction";
import { createMemo, type Accessor } from "solid-js";
import { notifyTarget, type NotifyTarget } from "../../state/cardOutcomes";
import { keepConversation } from "../../state/links";
import { devLoop } from "../../state/devLoopStart";
import { dl } from "../../state/devLoopStrings";
import { nt } from "../../state/notificationStrings";
import { commandList, usePlugins, useWorkFacts } from "../../state/plugins";
import { currentSearch, navigate } from "../../state/router";
import { runCommand } from "../../state/shellMenu";
import { followShow } from "../../state/showFollow";

export interface NotifyRun {
  /** The button's target; null without an action. */
  target: Accessor<NotifyTarget | null>;
  /** Why it cannot be pressed now; null when it can. */
  why: Accessor<string | null>;
  /** Follows it; false when it could not. */
  run: () => boolean;
}

/**
 * While the caller lives: what a notify's button does in `workspace`. `origin` is the card the
 * button belongs to, which alone tells where a restart it started is (state/devLoop.ts).
 */
export function useNotifyRun(workspace: Accessor<string | null>, action: Accessor<NotifyAction | undefined>, origin: Accessor<string | null>): NotifyRun {
  const target = createMemo(() => {
    const a = action();
    return a === undefined ? null : notifyTarget(a);
  });
  // The plugins are listened to only for a command: a link needs none.
  const plugins = usePlugins(() => (target()?.kind === "command" ? workspace() : null));
  const facts = useWorkFacts(() => plugins().data);
  /** The command named, when a plugin of the workspace offers it now (its `when` holding). */
  const command = createMemo(() => {
    const t = target();
    if (t?.kind !== "command" || workspace() === null) return null;
    return commandList(plugins().data, facts()).find((c) => c.key === t.command) ?? null;
  });
  const why = (): string | null => {
    const t = target();
    if (t === null) return null;
    if (t.kind === "unsupported") return t.why;
    if (t.kind === "app") {
      if (!devLoop.state.active) return dl("act.inactive");
      return devLoop.state.phase === "restarting" ? dl("act.restarting") : null;
    }
    if (t.kind === "command" && command() === null) {
      return plugins().status === "ready" || workspace() === null
        ? nt("act.unavailable", { command: t.command })
        : nt("act.loading");
    }
    return null;
  };
  const run = (): boolean => {
    const t = target();
    if (t === null || why() !== null) return false;
    // A link keeps the open conversation, as every link of a conversation does.
    if (t.kind === "route") {
      navigate(keepConversation(t.route, currentSearch()));
      return true;
    }
    // A `show:` link: the same handler as a message's chip.
    if (t.kind === "show") {
      followShow(t.show);
      return true;
    }
    if (t.kind === "app") {
      devLoop.request(origin());
      return true;
    }
    const c = command();
    const ws = workspace();
    if (c === null || ws === null) return false;
    void runCommand(ws, c.plugin, c.command, {});
    return true;
  };
  return { target, why, run };
}

/**
 * Presses a notify's button: follows it and records the press with `record`. An app action is
 * recorded first: the restart it may start ends the app before a later record could be sent.
 * Answers whether the button was followed.
 */
export async function followNotify(action: NotifyRun, record: () => Promise<void>): Promise<boolean> {
  if (action.target()?.kind === "app") {
    if (action.why() !== null) return false;
    await record();
    return action.run();
  }
  if (!action.run()) return false;
  await record();
  return true;
}
