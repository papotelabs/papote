// The `link-mcp` card (`papote.link_mcp`; wiki: External MCP servers › The card `link-mcp`;
// mockup mcp-links/card.html and card-linked.html), styled as the add-plugin card: "Link the
// <name> server to <workspace>?", the agent's reason, the address and the names its tools would
// take, the local address's confirmation when there is one, how it signs in, what the agent says
// it lends, then Test, Link and Decline…. Nothing is contacted before Test or Link. A link already
// defined but off here asks "Turn on here" and lists its real tools. Once answered it collapses to
// one line: linked (with its tool count), declined (with the reason), failed (with why), expired.
// Linked with OAuth, it needs a sign-in before it lends anything: the line says so and offers Sign
// in, the flow Settings › MCP servers uses (LinkMcpSignIn.tsx).
// The flow is state/linkMcpCard.ts; the parts are LinkMcpParts.tsx.

import type { Card } from "@bindings/Card";
import { Match, Show, Switch, createUniqueId, untrack } from "solid-js";
import { answerCard, messageOf } from "../../state/client";
import { escapeHidden } from "../../state/escapeHidden";
import { createLinkCard, linkMcpOutcomeOf, localOf } from "../../state/linkMcpCard";
import { cvt } from "../../state/conversationStrings";
import { testDraft } from "../../state/mcpLinks";
import { mcpHref } from "../../state/routes";
import { followLink } from "../../state/router";
import { Button, ButtonLink, TextField } from "../lib";
import { cx } from "../lib/native";
import { InvestigateError } from "../InvestigateButton";
import { LinkMark, lockedOpensPrompt } from "../settings/mcp/McpParts";
import { RichText } from "../settings/WithPart";
import { useAskerName, useNextAgentName } from "./askerContext";
import { ACTIONS, LINE, REQ } from "./look";
import { lmc, lmcCount } from "./linkMcpWords";
import { AddressRows, ContactNote, LocalConfirm, SignIn, ToolsBlock } from "./LinkMcpParts";
import { LinkedOauth } from "./LinkMcpSignIn";
import { CardHead, Settled } from "./parts";
import { cardBadge } from "./cardWords";
import { cardKey, forgetWhenSettled, keptDecline, linkAuths } from "./keptCards";

type LinkMcpRecord = Extract<Card, { kind: "link-mcp" }>;

export function LinkMcpCard(props: { card: LinkMcpRecord; workspace: string | null; workspaceName: string }) {
  const data = () => props.card.data;
  const name = () => escapeHidden(data().name);
  const outcome = () => linkMcpOutcomeOf(props.card.outcome);
  const asker = useAskerName();
  const settingsHref = () => mcpHref({ page: "link", link: data().id }, props.workspace);
  return (
    <Switch>
      <Match when={props.card.status === "pending"}>
        <Pending card={props.card} workspaceName={props.workspaceName} />
      </Match>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no"><span>{lmc("settled.expired", { name: name() })}</span></Settled>
      </Match>
      <Match when={props.card.status === "declined" || outcome()?.decision === "declined"}>
        <Settled tone="no">
          <span>
            <Show when={outcome()?.reason} fallback={lmc("settled.declined", { name: name() })}>
              {(r) => <>{lmc("settled.declinedWhy", { name: name(), reason: escapeHidden(r()) })}</>}
            </Show>
          </span>
        </Settled>
      </Match>
      <Match when={outcome()?.decision === "failed"}>
        <Settled tone="bad">
          <span>
            <Show when={outcome()?.reason} fallback={lmc("settled.failedBare", { name: name() })}>
              {(r) => <>{lmc("settled.failed", { name: name(), reason: r() })}</>}
            </Show>
          </span>
        </Settled>
      </Match>
      <Match when={outcome()?.decision === "linked" ? outcome() : null}>
        {(o) => (
          <LinkedOauth link={data().id} workspaceName={props.workspaceName}>
            {(signIn) => (
              <Settled tone="ok">
                <span data-linked={data().id}>
                  <RichText
                    text={signIn === null ? lmcCount("settled.linked", o().tools.length, { agent: asker() }) : lmc("settled.linkedOauth", { agent: asker() })}
                    parts={{ name: () => <b>{name()}</b> }}
                  />
                </span>
                {signIn}
                <ButtonLink emphasis="low" href={settingsHref()} data-action="mcp-link-settings" onPress={(e) => { followLink(e, settingsHref()); }}>
                  {lmc("settings")}
                </ButtonLink>
              </Settled>
            )}
          </LinkedOauth>
        )}
      </Match>
      <Match when={true}>
        {/* Answered without an outcome this shell can read: say so rather than nothing. */}
        <Settled tone="no">{props.card.fallback || name()}</Settled>
      </Match>
    </Switch>
  );
}

function Pending(props: { card: LinkMcpRecord; workspaceName: string }) {
  const data = () => props.card.data;
  const asker = useAskerName();
  /** Who reads a decline's reason: the agent that goes on, which the person may have changed. */
  const next = useNextAgentName();
  const card = createLinkCard(data, {
    test: testDraft,
    answer: (a) => answerCard(props.card.id, a),
    locked: (error) => lockedOpensPrompt(error, props.workspaceName),
    messageOf,
    keptAuth: untrack(() => linkAuths.get(cardKey(props.card))),
    onAuth: (auth) => { linkAuths.set(cardKey(props.card), auth); },
  });
  const s = card.state;
  let secretEl: HTMLInputElement | undefined;
  const secret = () => (card.showsSecret() ? (secretEl?.value ?? "") : "");
  // Busy while a request runs, and after an answer is taken until the patch settles the card.
  const busy = () => s.busy !== null || (s.taken && props.card.status === "pending");
  const local = () => localOf(data(), s);
  const failed = () => s.errors.form !== undefined || s.test.kind === "failed" || s.test.kind === "needsSignIn";

  // Kept under the card (keptCards.ts): the decline field and its reason, and the sign-in kind
  // picked; never the header name, a token or a secret.
  const { declining, setDeclining, reason, setReason } = keptDecline(props);
  forgetWhenSettled(props);
  const reasonId = createUniqueId();
  const titleId = createUniqueId();
  let reasonInput: HTMLInputElement | undefined;
  const openDecline = () => {
    setDeclining(true);
    queueMicrotask(() => reasonInput?.focus());
  };
  const linkWord = () => {
    if (s.busy === "link") return lmc("linking");
    if (data().existing) return lmc("turnOn");
    return failed() ? lmc("tryAgain") : lmc("link");
  };

  return (
    <fieldset class={cx(REQ, "min-inline-0")} aria-labelledby={titleId} data-link-mcp={data().id}>
      <CardHead icon={<LinkMark id={data().id} name={data().name} />} badge={cardBadge("link-mcp")} titleId={titleId}>
        <RichText
          text={lmc(data().existing ? "title.existing" : "title.new", { workspace: props.workspaceName })}
          parts={{ name: () => <b>{escapeHidden(data().name)}</b> }}
        />
      </CardHead>
      <p class={cx(LINE, "m-0 [overflow-wrap:anywhere]")}>
        <span class="text-muted">{lmc("reason", { agent: asker() })}</span> “{escapeHidden(data().reason)}”
      </p>
      <AddressRows data={data()} />
      <Show when={local()}>
        {(l) => (
          <LocalConfirm local={l()} checked={s.localConfirmed} error={s.errors.local} disabled={busy()} onChange={card.confirmLocal} />
        )}
      </Show>
      <Show when={!data().existing}>
        <SignIn card={card} data={data()} agent={asker()} disabled={busy()} secretField={(el) => { secretEl = el; }} />
      </Show>
      <ToolsBlock card={card} data={data()} agent={asker()} disabled={busy()} />
      <ContactNote data={data()} workspaceName={props.workspaceName} />
      <Show when={s.errors.form}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert" data-part="card-error">{m()}</p><InvestigateError surface="card" area="Link MCP server card" message={m()} details={{ Link: data().id, Conversation: props.card.conversationId }} /></>}</Show>
      <div class={ACTIONS}>
        <Show when={!data().existing && card.testable()}>
          <Button disabled={busy()} aria-busy={s.busy === "test"} data-action="mcp-card-test" onPress={() => void card.test(secret())}>
            {lmc("test")}
          </Button>
        </Show>
        <Button
          tone="primary"
          disabled={busy() || card.needsTick()}
          title={card.needsTick() ? lmc("tickFirst") : undefined}
          aria-busy={s.busy === "link"}
          data-action="mcp-card-link"
          onPress={() => void card.link(secret())}
        >
          {linkWord()}
        </Button>
        <Button
          emphasis="low"
          disabled={busy()}
          aria-expanded={declining()}
          aria-controls={reasonId}
          data-action="decline-open"
          onPress={() => { if (declining()) setDeclining(false); else openDecline(); }}
        >
          {lmc("decline")}
        </Button>
      </div>
      <form
        class="flex flex-wrap items-center gap-2 [&_.ui-text-field]:flex-[1_1_12rem] [&_.ui-text-field]:px-[0.5rem] [&_.ui-text-field]:py-[0.3rem] [&_.ui-text-field]:text-xs"
        id={reasonId}
        hidden={!declining()}
        onSubmit={(e) => {
          e.preventDefault();
          void card.decline(reason());
        }}
      >
        <TextField
          ref={reasonInput}
          aria-label={lmc("reasonLabel")}
          placeholder={cvt("card.reasonPlaceholder", { agent: next() })}
          maxLength={1000}
          value={reason()}
          onInput={(v) => { setReason(v); }}
        />
        <Button type="submit" disabled={busy()} data-action="decline">
          {lmc("declineSend")}
        </Button>
      </form>
    </fieldset>
  );
}

