// The `confirmation` card, as permission-cards-options.html's D ("tone ladder") draws it: one plain
// card whoever asks (an agent's `papote.confirm` or the core's gate), the action as its title, who
// asked in small words, then Confirm and Decline… with an optional reason. Its emphasis is earned
// by `why` (confirmTone): a careful card (`hard-to-undo`) gets the pending edge and the risk in a
// box, a notable one (outside the workspace, granting reach, a host) a stronger border and a plain
// note, a quiet one at most one muted line. Why Papote asks, the held tool and the details fold
// into "Why Papote asks you · details" at the foot; a careful card keeps its details in view, since
// they say what will happen, and so does a plugin's card that grants reach (the account card: its
// details list the scopes, all or none, so it has no checkboxes). Once answered it collapses to one line: confirmed, declined (with the
// reason) or expired. A right-click on the waiting card offers Copy text first, then Confirm and
// Decline… (which opens the reason) (cardMenus.ts): the Menu key or Shift+F10 focuses the first
// item, so an habitual Enter there must not answer the card.
// A plugin's own `confirm.ask` (`source: "plugin"`, PluginConfirmParts.tsx) heads the card with
// "<plugin> asks", shows its target and warnings, never offers an Always allow, and with
// `typeToConfirm` keeps Confirm off until the person typed that text exactly. With `choices` it
// draws one button per choice in place of Confirm and calls Decline… Cancel… (ConfirmChoices.tsx);
// once picked it settles to the choice's title. The gate's card of a command (`source: "gate"`,
// `papote.run_trimmed`) has choices too: Allow once, Always allow and Never (danger), drawn and
// answered the same way, its `target` (`program:cargo`) beside who asked. A permission card
// (`grant`, GrantFacts.tsx) draws the item, its size and the asker's reason on its face, its note
// naming the plugin that gets it; a large one is careful, with Allow and Deny of equal weight.

import type { Card } from "@bindings/Card";
import { Match, Show, Switch, createSignal, createUniqueId } from "solid-js";
import {
  cardAnswerErrorText,
  confirmNote,
  confirmOutcomeOf,
  confirmQuietLine,
  confirmTone,
  detailsInView,
  hostAllowedText,
  pluginWhoText,
  toolAllowedText,
} from "../../state/cardOutcomes";
import { agentsOf } from "../../state/choices";
import { knownConversation, messageOf } from "../../state/client";
import { shownAction } from "../../state/storedNames";
import { cvt } from "../../state/conversationStrings";
import { dmt } from "../../state/dockMenuStrings";
import { et } from "../../state/endStrings";
import { toolName } from "../../state/format";
import { useAskerName, useNextAgentName } from "./askerContext";
import { MarkdownView } from "../settings/MarkdownView";
import { cx } from "../lib/native";
import {
  ACTIONS,
  CONFIRM_DETAILS,
  CONFIRM_MORE,
  CONFIRM_MORE_BODY,
  CONFIRM_MORE_SUMMARY,
  CONFIRM_NOTE_TONE,
  CONFIRM_TITLE,
  CONFIRM_TONE,
  LINE_MUTED,
  REASON_FORM,
} from "./look";
import { AnswerError, Settled, createAnswer } from "./parts";
import { forgetWhenSettled, keptDecline } from "./keptCards";
import { EXPLAIN_IN_ROW, ExplainHere } from "../ExplainButton";
import { Button, Glyph, TextField } from "../lib";
import { SEPARATOR, contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { cardCopyEntries, confirmationEntries } from "./cardMenus";
import { PluginAsks, PluginFacts, TypeToConfirm, pluginNameOf, typedMatches, untilTyped } from "./PluginConfirmParts";
import { ConfirmChoices, choicesOf, pickedText } from "./ConfirmChoices";
import { GrantDecline, GrantFacts, granteeOf } from "./GrantFacts";

type ConfirmationRecord = Extract<Card, { kind: "confirmation" }>;

/** Its title as drawn: an agent's id in an old card's words named by its label (state/storedNames.ts). */
function cardAction(card: ConfirmationRecord): string {
  return shownAction(card.data, agentsOf(knownConversation(card.conversationId)?.workspace ?? null));
}

/** `workspaceName` is the workspace the conversation sits in, for the host card's "always allowed in …" line. */
export function ConfirmationCard(props: { card: ConfirmationRecord; workspaceName?: string }) {
  const data = () => props.card.data;
  const action = () => cardAction(props.card);
  const outcome = () => confirmOutcomeOf(props.card.outcome);
  const allowed = () => {
    const o = outcome();
    const host = data().host;
    const workspace = props.workspaceName ?? "this workspace";
    if (o && host) return hostAllowedText(o.decision, host, workspace);
    if (o && data().firstUse === true) return toolAllowedText(o.decision, toolName(data().tool ?? ""), workspace);
    return null;
  };
  return (
    <Switch>
      <Match when={props.card.status === "pending"}>
        <Pending card={props.card} workspaceName={props.workspaceName ?? "this workspace"} />
      </Match>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no">
          <span>
            {data().source === "plugin" ? cvt("card.pluginExpired") : "Expired: the turn ended before an answer"} · <b>{action()}</b> was not done
          </span>
        </Settled>
      </Match>
      <Match when={props.card.status === "declined" || outcome()?.decision === "declined"}>
        <Settled tone="no">
          <span>
            ✕ You declined: <b>{action()}</b>
            <Show when={outcome()?.reason}>{(r) => <>: “{r()}”</>}</Show>
          </span>
        </Settled>
      </Match>
      <Match when={allowed()}>
        {(text) => <Settled tone="ok"><span>✓ <b>{action()}</b> · {text()}</span></Settled>}
      </Match>
      <Match when={outcome()?.decision === "confirmed" && outcome()?.pick}>
        {(pick) => <Settled tone="ok"><span data-pick={pick()}>{pickedText(props.card, pick())}</span></Settled>}
      </Match>
      <Match when={outcome()?.decision === "confirmed"}>
        <Settled tone="ok"><span>✓ You confirmed: <b>{action()}</b></span></Settled>
      </Match>
      <Match when={true}>
        {/* Answered without an outcome this shell can read: say so rather than nothing. */}
        <Settled tone="no">{props.card.fallback || `${action()}: answered`}</Settled>
      </Match>
    </Switch>
  );
}

function Pending(props: { card: ConfirmationRecord; workspaceName: string }) {
  const data = () => props.card.data;
  /** A plugin's own `confirm.ask`: Confirm or Decline only, never an Always allow (the server refuses it). */
  const plugin = () => data().source === "plugin";
  const host = () => (plugin() ? undefined : data().host);
  /** A plugin tool's first call in the workspace: Allow once, Always allow <tool>, Decline…. */
  const firstUse = () => data().firstUse === true && !host() && !plugin();
  /**
   * A card with `choices`, a button each in place of Confirm (ConfirmChoices.tsx): a plugin's, or the
   * gate's card of a command (Allow once, Always allow, Never), answered with `confirm` and the pick.
   */
  const picks = () => (plugin() || data().source === "gate") && choicesOf(props.card).length > 0;
  /** The gate's card with choices: the item its Always allow and Never write (`program:cargo`). */
  const gateTarget = () => (!plugin() && picks() ? data().target : undefined);
  const held = () => toolName(data().tool ?? "");
  const asker = useAskerName();
  const next = useNextAgentName();
  /** Whose words a permission card's reason are: the plugin on its card, the agent that asked on any other. */
  const said = () => (plugin() ? pluginNameOf(data()) : asker());
  /** Who reads a decline's reason and the reply: the plugin on its card, on any other the agent that goes on. */
  const told = () => (plugin() ? pluginNameOf(data()) : next());
  /** A permission card's item, for whom, its size and reason (GrantFacts.tsx). */
  const grant = () => data().grant;
  /** A large permission: careful, and Deny as easy to reach as Allow. */
  const large = () => grant()?.size === "large";
  const tone = () => confirmTone(data().why, host() !== undefined, grant()?.size);
  // Who gets the reach: the plugin a permission card names, the plugin on its own card (an
  // account card), the agent on any other.
  const note = () => {
    const g = grant();
    const grantee = g ? { plugin: granteeOf(g), workspace: props.workspaceName, size: g.size } : undefined;
    return confirmNote(data().why, host() !== undefined, told(), grantee);
  };
  const careful = () => tone() === "careful";
  const inView = () => detailsInView(tone(), data().source, data().why, grant() !== undefined);
  const quietLine = () => (tone() === "quiet" ? confirmQuietLine(data().why, held(), props.workspaceName) : null);
  const confirmLabel = () => {
    if (large()) return cvt("card.grantAllow");
    if (host()) return cvt("card.hostOnce");
    return firstUse() ? "Allow once" : "Confirm";
  };
  // A refusal (`-32602`: the typed text did not match, an Always allow on a plugin's card) leaves
  // the card pending: the server's words show under its buttons and the person may answer again.
  const answer = createAnswer(() => props.card, (err) => cardAnswerErrorText(err, messageOf));
  /** `typeToConfirm`: Confirm stays off until the field holds it exactly; the answer carries it. */
  const want = () => data().typeToConfirm;
  const [typed, setTyped] = createSignal("");
  const typedOk = () => typedMatches(want(), typed());
  const confirm = () => {
    if (!typedOk()) return;
    const w = want();
    void answer.send(w !== undefined && w !== "" ? { kind: "confirmation", choice: "confirm", typed: typed() } : { kind: "confirmation", choice: "confirm" });
  };
  // The decline field and its reason come back as left (keptCards.ts); the answer never does.
  const { declining, setDeclining, reason, setReason } = keptDecline(props);
  // Forgotten once answered (the card's own drafts; the answer is never kept).
  forgetWhenSettled(props);
  const reasonId = createUniqueId();
  const titleId = createUniqueId();
  let reasonInput: HTMLInputElement | undefined;
  const decline = () => {
    const r = reason().trim();
    void answer.send(r === "" ? { kind: "confirmation", choice: "decline" } : { kind: "confirmation", choice: "decline", reason: r });
  };
  const openDecline = () => {
    const open = !declining();
    setDeclining(open);
    if (open) queueMicrotask(() => reasonInput?.focus());
  };
  return (
    <fieldset ref={(el) => {
        // Copy text first: the Menu key or Shift+F10 focuses the first item, and an habitual Enter
        // must not answer the card.
        contextMenu(el, () => [
          ...cardCopyEntries(props.card, (t) => { void copyText(t); }),
          SEPARATOR,
          ...confirmationEntries(
            { answered: props.card.status !== "pending", busy: answer.busy() },
            {
              confirm,
              alwaysAllow: () => void answer.send({ kind: "confirmation", choice: "always-allow" }),
              decline: () => { if (!declining()) openDecline(); else reasonInput?.focus(); },
            },
            host(),
            firstUse() ? held() : undefined,
          ).map(untilTyped(typedOk())).filter((e) => !picks() || typeof e !== "object" || e.id !== "confirm")
            .map((e) => (picks() && typeof e === "object" && e.id === "decline" ? { ...e, label: et("choice.cancel") } : e)),
        ]);
      }}
      class={CONFIRM_TONE[tone()]}
      aria-labelledby={titleId}
      data-source={data().source}
      data-why={data().why}
      data-tone={tone()}
    >
      <Show when={plugin()}>
        <PluginAsks data={data()} agent={asker()} />
      </Show>
      <div class="flex items-start gap-2">
        <div class={cx(CONFIRM_TITLE, "min-inline-0 flex-1")} id={titleId}>
          {host() ? cvt("card.hostTitle", { agent: asker(), host: host() ?? "" }) : cardAction(props.card)}
        </div>
        <ExplainHere class={EXPLAIN_IN_ROW} />
      </div>
      <Show when={plugin()} fallback={
        <p class={cx(LINE_MUTED, "m-0")}>
          {cvt("card.askedBy", { agent: asker() })}
          <Show when={gateTarget()}>{(target) => <> · <span class="font-mono" data-gate-target="">{target()}</span></>}</Show>
          <Show when={quietLine()}>{(line) => <> · {line()}</>}</Show>
        </p>
      }>
        <PluginFacts data={data()} />
      </Show>
      <Show when={grant()}>{(g) => <GrantFacts grant={g()} who={said()} />}</Show>
      <Show when={note()}>
        {(n) => (
          <div class={careful() ? CONFIRM_NOTE_TONE.careful : CONFIRM_NOTE_TONE.notable} data-note="">
            <Glyph name={n().icon} />
            <span>{n().text}</span>
          </div>
        )}
      </Show>
      <Show when={inView() && data().details.trim()}>
        {/* No code copy: the core may quote a plugin's words here (a tool's description), so who raised the card says not who wrote each block. */}
        <div class={CONFIRM_DETAILS}><MarkdownView text={data().details} plugin="papote" look="notes" /></div>
      </Show>
      <Show when={want()}>
        {(w) => (
          <TypeToConfirm want={w()} value={typed()} disabled={answer.busy()} onInput={setTyped} onEnter={confirm} />
        )}
      </Show>
      <div class={ACTIONS}>
        <Show when={picks()} fallback={
          <Button
            tone={large() ? "neutral" : "primary"}
            disabled={answer.busy() || !typedOk()}
            title={typedOk() ? undefined : cvt("card.typeFirst")}
            data-action="confirm"
            onPress={confirm}
          >
            {confirmLabel()}
          </Button>
        }>
          <ConfirmChoices card={props.card} busy={answer.busy()} send={(a) => { void answer.send(a); }} />
        </Show>
        <Show when={firstUse()}>
          <Button
            disabled={answer.busy()}
            data-action="always-allow"
            onPress={() => void answer.send({ kind: "confirmation", choice: "always-allow" })}
          >
            Always allow <span class="font-mono">{held()}</span>
          </Button>
        </Show>
        <Show when={host()}>
          {(h) => (
            <Button
              disabled={answer.busy()}
              data-action="always-allow"
              onPress={() => void answer.send({ kind: "confirmation", choice: "always-allow" })}
            >
              {cvt("card.hostAlways", { host: h() })}
            </Button>
          )}
        </Show>
        <Show when={large()} fallback={
          <Button
            emphasis="low"
            disabled={answer.busy()}
            aria-expanded={declining()}
            aria-controls={reasonId}
            data-action="decline-open"
            onPress={openDecline}
          >
            {picks() ? et("choice.cancel") : dmt("confirm.decline")}
          </Button>
        }>
          <GrantDecline busy={answer.busy()} reasonOpen={declining()} reasonId={reasonId} onDeny={decline} onReason={openDecline} />
        </Show>
      </div>
      <form class={REASON_FORM} id={reasonId} hidden={!declining()} onSubmit={(e) => { e.preventDefault(); decline(); }}>
        <TextField
          ref={reasonInput}
          aria-label="Reason, optional"
          placeholder={cvt("card.reasonPlaceholder", { agent: told() })}
          maxLength={1000}
          value={reason()}
          onInput={(v) => { setReason(v); }}
        />
        <Button type="submit" disabled={answer.busy()} data-action={large() ? "decline-reason" : "decline"}>
          {large() ? cvt("card.grantDenyWithReason") : "Decline"}
        </Button>
      </form>
      <AnswerError error={answer.error()} />
      <WhyAsked card={props.card} workspaceName={props.workspaceName} agent={asker()} next={next()} detailsShown={inView()} />
    </fieldset>
  );
}

/**
 * The folded foot: why Papote asks (the gate holds it, the approval mode, a host, or the agent
 * asked), that only the person can answer, the held tool in mono, then the details Markdown
 * unless the card already shows them. `agent`: who asked; `next`: who waits and reads the answer.
 */
function WhyAsked(props: { card: ConfirmationRecord; workspaceName: string; agent: string; next: string; detailsShown: boolean }) {
  const data = () => props.card.data;
  const gate = () => data().source === "gate";
  const host = () => (data().source === "plugin" ? undefined : data().host);
  const held = () => toolName(data().tool ?? "");
  const plugin = () => data().source === "plugin";
  const reason = () => {
    if (plugin()) return pluginWhoText(pluginNameOf(data()), data().accountCard);
    if (host()) return cvt("card.hostWho");
    if (!gate()) return cvt("card.agentAsks", { agent: props.agent });
    return held() === "papote.run_trimmed" ? cvt("card.approvalMode") : cvt("card.gateHolds");
  };
  return (
    <details class={CONFIRM_MORE} data-why-asked="">
      <summary class={CONFIRM_MORE_SUMMARY}>{gate() ? cvt("card.moreGate") : cvt("card.moreWhy")}</summary>
      <div class={CONFIRM_MORE_BODY}>
        <p>{reason()} {cvt("card.onlyYou", { agent: props.next })}</p>
        <Show when={host()}>
          <p data-host-choices="">{cvt("card.hostChoices", { workspace: props.workspaceName })}</p>
        </Show>
        <Show when={gate() && !host()}>
          <p>{cvt("card.declineNote", { agent: props.next })}</p>
        </Show>
        <Show when={gate() && (data().choices ?? []).length > 0 && data().target}>
          {(target) => <p data-gate-choices="">{cvt("card.gateChoices", { target: target(), workspace: props.workspaceName })}</p>}
        </Show>
        <Show when={plugin()}>
          <p>{cvt("card.pluginDecline", { plugin: pluginNameOf(data()) })}</p>
        </Show>
        <Show when={held()}>{(tool) => <p class="font-mono text-text">{tool()}</p>}</Show>
        <Show when={!props.detailsShown && data().details.trim()}>
          <div class={CONFIRM_DETAILS}><MarkdownView text={data().details} plugin="papote" look="notes" /></div>
        </Show>
      </div>
    </details>
  );
}
