// The `permission-refused` card, as core-cards.html's #k-permission-refused draws it: "<plugin> was
// refused <a connection>", the target (with its access for a file) and the tool call that hit
// it, then Allow once (not for a file), Always allow, Keep refused. The turn does not wait: the
// call has already failed, so the card stays answerable while the conversation is working.
//
// The core's own refusals (owner `papote`: a host refused to its command tool `papote.run_trimmed`)
// name Papote, not a plugin. Papote keeps no grant of its own: Always allow adds an allow row at the
// top of the conversation's approval level in the workspace, and Never adds the item to its Always
// deny list, both on Settings › Agents & models › Approval levels, where the card links.
//
// Once answered it collapses to one line. Always allow on a file card says the grant applies
// when the plugin next starts and offers Reload (`choice: "reload"`), after which it says so. A
// right-click on the waiting card offers Copy text first, then its buttons, in their words (cardMenus.ts):
// the Menu key or Shift+F10 focuses the first item, so an habitual Enter there must not grant.

import type { Card } from "@bindings/Card";
import type { PermissionChoice } from "@bindings/PermissionChoice";
import { cx } from "../lib/native";
import { Match, Show, Switch, createUniqueId } from "solid-js";
import { messageOf } from "../../state/client";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import { RESOURCE, isCoreRefusal, ownerName, refusedErrorText, refusedLargeOf, refusedOutcomeOf } from "../../state/refused";
import { pluginGrantsHref } from "../../state/pluginPage";
import { followLink, settingsHref } from "../../state/router";
import { LARGE_WORDS, RUNS_AS_YOU } from "../../state/sandboxLines";
import { ACTIONS, LINE, LINE_MUTED, REQ_BAD } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { Button, Glyph } from "../lib";
import { SizeChip } from "../settings/SizeChip";
import { TOOL_LINK } from "../dock/look";
import { PCHIP, PCHIP_BIG, PERMS, PLABEL, PLABEL_BIG } from "../plugins/grantLook";
import { SEPARATOR, contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { cardCopyEntries, refusedEntries, refusedLabel } from "./cardMenus";
import { useNextAgentName } from "./askerContext";
import { cw } from "./cardWords";
import { InvestigateButton } from "../InvestigateButton";
import { conversationRef } from "../../state/investigate";

type RefusedRecord = Extract<Card, { kind: "permission-refused" }>;

interface Props {
  card: RefusedRecord;
  workspace: string | null;
  workspaceName: string;
}

export function PermissionRefusedCard(props: Props) {
  const data = () => props.card.data;
  const outcome = () => refusedOutcomeOf(props.card.outcome);
  const plugins = usePlugins(() => props.workspace);
  const name = () => ownerName(data().plugin, (id) => nameIn(plugins().data, id));
  return (
    <Switch>
      <Match when={props.card.status === "pending"}>
        <Pending {...props} name={name()} />
      </Match>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no">
          <span>Expired: the turn ended before an answer · <b>{data().target}</b> stays refused</span>
        </Settled>
      </Match>
      <Match when={outcome()?.choice === "allowed-once"}>
        <Settled tone="ok"><span>✓ Allowed once for this turn: <b>{data().target}</b></span></Settled>
      </Match>
      <Match when={outcome()?.choice === "allowed-always"}>
        <Settled tone="ok">
          <span>
            ✓ Always allowed {isCoreRefusal(data().plugin) ? "by the approval level" : `for ${name()}`} in {props.workspaceName}: <b>{data().target}</b>
            <Show when={outcome()?.reload === "done"}> · {name()} reloaded, so it applies now</Show>
          </span>
        </Settled>
        <Show when={outcome()?.reload === "pending"}>
          <ReloadLine card={props.card} name={name()} />
        </Show>
      </Match>
      <Match when={outcome()?.choice === "refused"}>
        <Settled tone="no"><span>✕ Kept refused: <b>{data().target}</b></span></Settled>
      </Match>
      <Match when={outcome()?.choice === "blocked"}>
        <Settled tone="no">
          <span>
            <Glyph name="x" /> {isCoreRefusal(data().plugin) ? "Always denied" : `Blocked for ${name()}`} in {props.workspaceName}: <b>{data().target}</b>
          </span>
        </Settled>
      </Match>
      <Match when={true}>
        {/* Answered without an outcome this shell can read: say so rather than nothing. */}
        <Settled tone="no">{props.card.fallback || `${data().plugin}: answered`}</Settled>
      </Match>
    </Switch>
  );
}

/** After Always allow on a file card: the grant waits for the plugin's next start. */
function ReloadLine(props: { card: RefusedRecord; name: string }) {
  // The card is already answered; what waits here is the reload, until `reload` turns `done`.
  const answer = createAnswer(
    () => ({ id: props.card.id, status: refusedOutcomeOf(props.card.outcome)?.reload === "pending" ? "pending" : null }),
    (err) => refusedErrorText(err, "reload", true, messageOf),
  );
  return (
    <div class="flex flex-wrap items-center gap-2" data-reload="pending">
      <span class={LINE}>Applies when the plugin next starts.</span>
      <Button
        disabled={answer.busy()}
        data-action="reload"
        title={`Restarts ${props.name} in this workspace`}
        onPress={() => void answer.send({ kind: "permission-refused", choice: "reload" })}
      >
        Reload
      </Button>
      <AnswerError error={answer.error()} />
    </div>
  );
}

function Pending(props: Props & { name: string }) {
  const data = () => props.card.data;
  // Who goes on and reads the answer: the agent running when the turn goes on.
  const next = useNextAgentName();
  const held = () => data().waiting === true;
  const res = () => RESOURCE[data().resource];
  const titleId = createUniqueId();
  // The words of a failure name the button pressed: the last one sent.
  let last: PermissionChoice = "keep-refused";
  const answer = createAnswer(
    () => props.card,
    (err) => refusedErrorText(err, last, data().resource === "file", messageOf),
  );
  const press = (choice: PermissionChoice) => {
    if (answer.busy()) return;
    last = choice;
    void answer.send({ kind: "permission-refused", choice });
  };
  const grants = () => pluginGrantsHref(data().plugin, props.workspace);
  const core = () => isCoreRefusal(data().plugin);
  const levelsHref = () => `${settingsHref("agents/approval-levels", props.workspace)}#always-deny`;
  return (
    <fieldset
      ref={(el) => {
        // Copy text first, as on a confirmation: a focused first item must not grant on an habitual Enter.
        contextMenu(el, () => [
          ...cardCopyEntries(props.card, (t) => { void copyText(t); }),
          SEPARATOR,
          ...refusedEntries(
            { answered: props.card.status !== "pending", busy: answer.busy(), allowOnce: data().allowOnce, waiting: held(), file: data().resource === "file" },
            press,
          ),
        ]);
      }}
      class={cx(REQ_BAD, "min-inline-0")}
      aria-labelledby={titleId}
      data-plugin={data().plugin}
      data-resource={data().resource}
    >
      <CardTitle icon={<Glyph name="lock" />} kind="permission-refused">
        <span id={titleId}>{props.name} was refused {res().noun}</span>
      </CardTitle>
      <dl class={PERMS}>
        <dt data-perm={data().resource}>
          <Glyph name={res().icon} /> {res().label}
        </dt>
        <dd>
          <span class={PCHIP_BIG} data-target="">
            {data().target}
            <Show when={data().access}>{(a) => <i>{a()}</i>}</Show>
          </span>
          <Show when={data().size}>{(size) => <SizeChip size={size()} />}</Show>
          <Show when={data().resource === "program"}>
            <span class={PLABEL}>{RUNS_AS_YOU}</span>
          </Show>
          <Show when={refusedLargeOf(data())}>
            {(large) => <span class={PLABEL_BIG} data-large={large()}>{LARGE_WORDS[large()]}</span>}
          </Show>
        </dd>
        <Show when={data().tool}>
          {(tool) => (
            <>
              <dt><Glyph name="tools" /> During</dt>
              <dd><span class={PCHIP}>{tool()} <i>the tool call that hit it</i></span></dd>
            </>
          )}
        </Show>
      </dl>
      <p class={LINE}>
        <Show when={core()} fallback={<>{props.name}'s permissions in {props.workspaceName} don't list this.</>}>
          The approval level of this conversation in {props.workspaceName} asks before its commands reach this{data().resource === "network" ? " host" : ""}.
        </Show>{" "}
        <Show
          when={data().waiting}
          fallback={<>{cw("refused.failed", { agent: next() })}</>}
        >
          The call is waiting for your answer: it goes on if you allow this, and is refused if you don't.
        </Show>
      </p>
      <Show when={!data().allowOnce}>
        <p class={LINE_MUTED}>
          A plugin reaches a new file only when it next starts, so there is no Allow once here: Always allow, then
          Reload.
        </p>
      </Show>
      <div class={ACTIONS}>
        <Show when={data().allowOnce}>
          <Button
            tone="primary"
            disabled={answer.busy()}
            data-action="allow-once"
            onPress={() => { press("allow-once"); }}
          >
            {refusedLabel("allow-once", held())}
          </Button>
        </Show>
        <Button
          disabled={answer.busy()}
          data-action="always-allow"
          onPress={() => { press("always-allow"); }}
        >
          {refusedLabel("always-allow", held())}
        </Button>
        <Button
          emphasis="low"
          disabled={answer.busy()}
          data-action="keep-refused"
          onPress={() => { press("keep-refused"); }}
        >
          {refusedLabel("keep-refused", held())}
        </Button>
        <Show when={data().resource !== "file"}>
          <Button
            emphasis="low"
            disabled={answer.busy()}
            data-action="never"
            title="Refuse this at once from now on, with no card"
            onPress={() => { press("never"); }}
          >
            {refusedLabel("never", held())}
          </Button>
        </Show>
        <InvestigateButton
          context={() => {
            const d = data();
            const details: Record<string, string> = { "Card kind": props.card.kind, Workspace: props.workspaceName, Target: d.target };
            if (d.access !== undefined) details["Access"] = d.access;
            if (d.size !== undefined) details["Size"] = d.size;
            details["Call"] = d.waiting === true ? "waiting for the answer" : "already failed";
            return {
              surface: "permission-refused",
              message: `${props.name} was refused ${res().noun}: ${d.target}`,
              conversation: conversationRef(props.card.conversationId),
              plugin: d.plugin,
              ...(d.tool === undefined ? {} : { tool: { name: d.tool } }),
              code: d.resource,
              details,
              at: props.card.createdAt,
            };
          }}
        />
      </div>
      <Show
        when={core()}
        fallback={
          <p class={LINE_MUTED}>
            <Show when={data().allowOnce}><b>Allow once</b>: for the rest of this turn. </Show>
            <b>Always allow</b>: added to {props.name}'s granted permissions in {props.workspaceName} (its manifest is not
            changed). <Show when={data().resource !== "file"}><b>Never</b>: added to what it may not touch, so it is refused with no card. </Show>Listed under{" "}
            <a class={TOOL_LINK} href={grants()} data-link="plugin-grants" onClick={(e) => { followLink(e, grants()); }}>
              What it may touch
            </a>{" "}
            on its settings page.
          </p>
        }
      >
        <p class={LINE_MUTED} data-core-levels="">
          <Show when={data().allowOnce}><b>Allow once</b>: for the rest of this turn. </Show>
          <b>Always allow</b>: a row at the top of this conversation's approval level in {props.workspaceName}.{" "}
          <Show when={data().resource !== "file"}><b>Never</b>: added to {props.workspaceName}'s Always deny list, refused with no card. </Show>
          Both are changed in{" "}
          <a class={TOOL_LINK} href={levelsHref()} data-link="approval-levels" onClick={(e) => { followLink(e, levelsHref()); }}>
            Settings › Agents & models › Approval levels
          </a>.
        </p>
      </Show>
      <AnswerError error={answer.error()} />
    </fieldset>
  );
}
