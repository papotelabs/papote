// The `notification` card (`papote.notify`), as core-cards.html's #k-notification draws it: one line
// with a bell, the title, the body, and the optional button. The turn does not wait and the card has
// no status. The button runs only when the person presses it: an in-app link opens, a plugin's
// `shell.command` runs if it is there and its `when` holds now; then `card.answer { kind:
// "notification" }` records the press (outcome `{ pressed: true }`). A second press runs the action
// again but records nothing new. A button the shell cannot follow is drawn greyed with why. The
// same button is followed the same way from the bell and its toast (notifyRun.ts). An app action
// (`papote.request_restart`'s Rebuild and restart, mockup restart-request.html) records the press
// first, then asks the dev loop (the pre-flight); outside the loop it is greyed with where to
// restart, and a refused restart shows its message under it. A notice the core raised about an MCP
// link (`data.mcpLink`, mockup mcp-links/notice.html) offers what the link's status needs instead:
// Sign in, Set token… or Review (LinkMcpSignIn.tsx). An error under its button (the press not
// recorded, the restart refused) offers Investigate. The one notification with a status, the
// "Conversation prepared" card of `papote.call_agent` mode `new`, turns `declined` when the person
// rejects that conversation (`conversation.reject`): it says Rejected and drops its button, which
// would lead to a deleted conversation; Undo (`conversation.restore`) sets it back to null.

import type { Card } from "@bindings/Card";
import { cx } from "../lib/native";
import { Show, createMemo, createUniqueId } from "solid-js";
import { cardAnswerErrorText, notifyPressed, notifyTarget, type NotifyTarget } from "../../state/cardOutcomes";
import { messageOf } from "../../state/client";
import { dl } from "../../state/devLoopStrings";
import { nt } from "../../state/notificationStrings";
import { DevRestartNote } from "./DevRestartNote";
import { McpNoticeAction, McpNoticeFollow } from "./LinkMcpSignIn";
import { followNotify, useNotifyRun } from "./notifyRun";
import { CARD_HEAD_END, KLINE, KLINE_TITLE, LINE_MUTED } from "./look";
import { cardBadge } from "./cardWords";
import { EXPLAIN_IN_LINE, ExplainHere } from "../ExplainButton";
import { AnswerError, Settled, createAnswer } from "./parts";
import { Button, Glyph } from "../lib";
import { BADGE_CORE } from "../look";
import { InvestigateButton } from "../InvestigateButton";
import { restartNoteOf } from "../../state/devLoop";
import { devLoop } from "../../state/devLoopStart";
import { conversationRef } from "../../state/investigate";

type NotificationRecord = Extract<Card, { kind: "notification" }>;

export function NotificationCard(props: { card: NotificationRecord; workspace: string | null; workspaceName: string }) {
  const data = () => props.card.data;
  const target = createMemo(() => {
    const action = data().action;
    return action === undefined ? null : notifyTarget(action);
  });
  const pressed = () => notifyPressed(props.card.outcome);
  // The conversation this card opens was rejected: its button would lead nowhere.
  const rejected = () => props.card.status === "declined";
  return (
    <div class="flex flex-col gap-1" data-pressed={pressed() ? "" : undefined} data-rejected={rejected() ? "" : undefined}>
      <fieldset class={cx(KLINE, "m-0 min-inline-0")} aria-label={`Notification: ${data().title}`}>
        <Glyph name={target()?.kind === "app" ? "refresh-cw" : "bell"} />
        <span class={KLINE_TITLE}>{data().title}</span>
        <Show when={data().body}>{(b) => <span class="text-muted whitespace-pre-wrap">{b()}</span>}</Show>
        <span class="flex-1" />
        <Show when={!rejected() && target()}>{(t) => <ActionButton card={props.card} target={t()} workspace={props.workspace} />}</Show>
        <Show when={data().mcpLink}>{(link) => <McpNoticeAction link={link()} workspace={props.workspace} workspaceName={props.workspaceName} />}</Show>
        {/* The badge and the "?" as one unit, as every card's head keeps them (look.ts CARD_HEAD_END). */}
        <span class={CARD_HEAD_END}>
          <span class={BADGE_CORE}>{cardBadge("notification")}</span>
          <ExplainHere class={EXPLAIN_IN_LINE} />
        </span>
      </fieldset>
      <Show when={data().mcpLink}>{(link) => <McpNoticeFollow link={link()} />}</Show>
      <Show when={rejected()}>
        <Settled tone="no"><span>{nt("card.rejected")}</span></Settled>
      </Show>
      <Show when={!rejected() && pressed() && target()}>
        {(t) => (
          <Settled tone="ok">
            <Show when={commandOf(t())} fallback={<span>✓ Pressed: <b>{t().label}</b></span>}>
              {(c) => <span>✓ Pressed: ran <b class="font-mono">{c()}</b></span>}
            </Show>
          </Settled>
        )}
      </Show>
    </div>
  );
}

function commandOf(t: NotifyTarget): string | null {
  return t.kind === "command" ? t.command : null;
}

function ActionButton(props: { card: NotificationRecord; target: NotifyTarget; workspace: string | null }) {
  const answer = createAnswer(() => props.card, (err) => cardAnswerErrorText(err, messageOf));
  const action = useNotifyRun(() => props.workspace, () => props.card.data.action, () => props.card.id);
  const why = action.why;
  const whyId = createUniqueId();
  // The press is recorded once; a second press runs the action again and records nothing new.
  /** An error the card shows: its press could not be recorded, or the restart it asked for was refused. */
  const failure = () => answer.error() ?? (props.target.kind === "app" ? restartNoteOf(devLoop.state, props.card.id).error : null);
  const record = async () => {
    if (!notifyPressed(props.card.outcome)) await answer.send({ kind: "notification" });
  };
  const press = async () => {
    if (why() !== null || answer.busy()) return;
    await followNotify(action, record);
  };
  const title = () => {
    const w = why();
    if (w !== null) return w;
    if (props.target.kind === "command") return nt("act.runs", { command: props.target.command });
    return props.target.kind === "app" ? dl("act.restartTitle") : undefined;
  };
  return (
    <>
      <Button
        size="small"
        tone={props.target.kind === "app" ? "primary" : undefined}
        disabled={why() !== null || answer.busy()}
        title={title()}
        aria-describedby={why() === null ? undefined : whyId}
        data-action="notify-action"
        data-target={props.target.kind}
        onPress={() => void press()}
      >
        {props.target.label}
        {/* What it runs is on the button itself, never only in its tooltip: a plugin chooses the label. */}
        <Show when={props.target.kind === "command" ? props.target.command : null}>
          {(command) => <span class="font-mono opacity-80" data-notify-runs="">{nt("act.runsShort", { command: command() })}</span>}
        </Show>
      </Button>
      <Show when={why()}>{(w) => <span class={LINE_MUTED} id={whyId} data-notify-why="">{w()}</span>}</Show>
      <Show when={props.target.kind === "app"}><DevRestartNote origin={props.card.id} error={true} /></Show>
      <AnswerError error={answer.error()} />
      <Show when={failure()}>
        {(message) => (
          <InvestigateButton
            context={() => ({
              surface: "notification",
              message: message(),
              conversation: conversationRef(props.card.conversationId),
              ...(props.card.owner === "papote" ? {} : { plugin: props.card.owner }),
              code: props.target.kind,
              details: {
                "Card kind": props.card.kind,
                Title: props.card.data.title,
                Button: props.target.label,
                ...(props.target.kind === "command" ? { Command: props.target.command } : {}),
              },
              at: new Date(),
            })}
          />
        )}
      </Show>
    </>
  );
}
