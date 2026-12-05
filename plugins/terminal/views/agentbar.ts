// The header of an agent's session (wiki: Terminal plugin, The person's control, "An agent's
// session is marked"; the mockup's `#agent-bar`; step 20b): above the screen of a session an agent
// opened, a `bot` badge, "Opened by an agent: <title>" ("Opened by an agent." without a title) and
// a link to its conversation. Of the mockup's bar only that is built: "Agent is typing" and Take
// over are step 23. The title is `owner.title` of the listing; the tab's pill is {@link agentMark}.

import { el, insert, remove, workspaceLink, type ElementNode, type MutationRecord, type TabMark } from "@papote/plugin/view";
import type { Session } from "./model.ts";
import type { Strings } from "./strings.ts";

/**
 * The link to the conversation of `session`, staying on this session: `?c=` opens the
 * conversation beside the Terminal tab (wiki: URL format). `null` without a conversation id.
 */
export function conversationLink(session: Session): string | null {
  if (session.conversation === null) return null;
  return workspaceLink(["terminal"], { session: session.id, c: session.conversation });
}

/**
 * The pill after the tab's label for a live agent's `session`: `bot` and the conversation's title
 * (no text without one). `undefined` for the person's session and for a restored tab, which has
 * no live owner and keeps what it showed before the title existed.
 */
export function agentMark(session: Session, words: Strings): TabMark | undefined {
  if (!session.agent || session.restored) return undefined;
  if (session.title === null) return { icon: "bot", label: words.t("agent.mark") };
  return { icon: "bot", text: session.title, label: words.t("agent.markTitle", { title: session.title }) };
}

/** The header's row for an agent's `session`. */
export function agentHeader(session: Session, words: Strings): ElementNode<"ui-row"> {
  const href = conversationLink(session);
  return el("ui-row", { gap: 2, align: "center", padInline: 2, wrap: true }, [
    el("ui-badge", { icon: "bot", tone: "primary" }, [words.t("agent.badge")]),
    el("ui-text", { size: "small" }, [session.title === null ? words.t("agent.opened") : words.t("agent.openedTitle", { title: session.title })]),
    ...(href === null ? [] : [el("ui-text", { size: "small" }, [el("ui-link", { href }, [words.t("agent.conversation")])])]),
  ]);
}

/** The place above the screen for {@link agentHeader}: redrawn only when the session shown changes. */
export class AgentBar {
  readonly node = el("ui-stack", {}, []);
  /** What it shows, as a key (session, conversation); "" for nothing. */
  private key = "";

  /** The records that make it show `session`'s header when an agent opened it, else nothing. */
  records(session: Session | undefined, words: Strings): MutationRecord[] {
    const show = session?.agent === true;
    const key = show ? `${session.id}:${session.conversation ?? ""}:${session.title ?? ""}` : "";
    if (key === this.key) return [];
    const out: MutationRecord[] = this.key === "" ? [] : [remove(this.node, 0)];
    this.key = key;
    if (show) out.push(insert(this.node, 0, agentHeader(session, words)));
    return out;
  }
}
