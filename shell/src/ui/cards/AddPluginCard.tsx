// The `add-plugin` card (`papote.propose_plugin`), as core-cards.html's #k-add-plugin draws it:
// "Add the <name> plugin to <workspace>?", the agent's reason, what it lends, what it asks for (and
// the plugins added with it, each with its own grants), then Add <name> and Decline… with an
// optional reason. Once answered it collapses to one line: added (with what came with it),
// declined (with the reason), failed (with why), or expired.
//
// The card's data is fixed once shown; Add adds exactly that (the core refuses with `changed` and
// the card ends `failed` if the manifests moved since). A plugin not installed yet (`data.install`)
// shows where it is installed from instead of what it lends and asks for, and Add installs it
// first (AddPluginInstall.tsx).

import type { Card } from "@bindings/Card";
import { For, Match, Show, Switch, createUniqueId } from "solid-js";
import { RpcFailure, codes } from "../../api/rpc";
import { messageOf, useWorkspace } from "../../state/client";
import { addOutcomeOf, changeErrorText, lendChips, listWords, nameIn } from "../../state/pluginAdmin";
import { requiresSentence } from "../../state/pluginCountStrings";
import { answerDeclined, defaultDeclined, toggled, type Declined } from "../../state/requests";
import { usePlugins } from "../../state/plugins";
import { backendOf, programFlagsOf } from "../../state/sandboxLines";
import { hostFlagsOf } from "../../state/hostLines";
import { folderOf, liveUnusable, unusableList } from "../../state/unusable";
import { GrantList } from "../plugins/GrantList";
import { PluginLogo } from "../settings/PluginLogo";
import { ACTIONS, LINE, LINE_MUTED, REQ } from "./look";
import { AnswerError, CardHead, Settled, createAnswer } from "./parts";
import { useAskerName, useNextAgentName } from "./askerContext";
import { cardBadge, cw } from "./cardWords";
import { addPluginDeclined, cardKey, forgetWhenSettled, keptDecline } from "./keptCards";
import { cvt } from "../../state/conversationStrings";
import { InstallLines, ListedLogo, createCardInstall } from "./AddPluginInstall";
import { installAnswerErrorText } from "../../state/addPluginInstall";
import { Button, Chip, TextField } from "../lib";
import { cx } from "../lib/native";
import { BADGE } from "../look";

/** The failures of Add the card words itself (changeErrorText); the rest are messageOf's. */
const OWN_WORDS: ReadonlySet<number> = new Set([codes.conflict, codes.busy, codes.pluginUnavailable, codes.notFound]);

type AddPluginRecord = Extract<Card, { kind: "add-plugin" }>;

/** `workspace`: the conversation's workspace (the tool is offered only in one); `workspaceName` its display name. */
export function AddPluginCard(props: { card: AddPluginRecord; workspace: string | null; workspaceName: string }) {
  const data = () => props.card.data;
  const outcome = () => addOutcomeOf(props.card.outcome);
  // Names of the plugins added with it: from the card first, else the workspace's plugins.
  const plugins = usePlugins(() => props.workspace);
  const nameOf = (id: string) =>
    id === data().id ? data().name : (data().requires.find((r) => r.id === id)?.name ?? nameIn(plugins().data, id));
  const asker = useAskerName();
  return (
    <Switch>
      <Match when={props.card.status === "pending"}>
        <Pending card={props.card} workspace={props.workspace} workspaceName={props.workspaceName} nameOf={nameOf} />
      </Match>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no"><span>Expired: the turn ended before an answer · <b>{data().name}</b> was not added</span></Settled>
      </Match>
      <Match when={props.card.status === "declined" || outcome()?.decision === "declined"}>
        <Settled tone="no">
          <span>
            ✕ You declined <b>{data().name} {data().version}</b>
            <Show when={outcome()?.reason}>{(r) => <>: “{r()}”</>}</Show>
          </span>
        </Settled>
      </Match>
      <Match when={outcome()?.decision === "failed"}>
        <Settled tone="bad">
          <span>
            ✕ <b>{data().name} {data().version}</b> could not be added to {props.workspaceName}
            <Show when={outcome()?.reason}>{(r) => <>: {r()}</>}</Show>
          </span>
        </Settled>
      </Match>
      <Match when={outcome()?.decision === "added"}>
        <Settled tone="ok">
          <span>
            ✓ You added <b>{data().name} {data().version}</b> to {props.workspaceName}: {cw("add.reaches", { agent: asker() })}
            <Show when={(outcome()?.alsoAdded.length ?? 0) > 0}>
              {" "}· also added, as it requires them: {listWords(outcome()?.alsoAdded.map(nameOf) ?? [])}
            </Show>
          </span>
        </Settled>
      </Match>
      <Match when={true}>
        {/* Answered without an outcome this shell can read: say so rather than nothing. */}
        <Settled tone="no">{props.card.fallback || `${data().name}: answered`}</Settled>
      </Match>
    </Switch>
  );
}

function Pending(props: {
  card: AddPluginRecord;
  workspace: string | null;
  workspaceName: string;
  nameOf: (id: string) => string;
}) {
  const data = () => props.card.data;
  const asker = useAskerName();
  /** Who reads a decline's reason: the agent that goes on, which the person may have changed. */
  const next = useNextAgentName();
  const plugins = usePlugins(() => props.workspace);
  // The card's `unusableHere` was judged when it was proposed: a folder set since clears its
  // `noFolder` entries (nothing is added: the core is the only judge).
  const wsTopic = useWorkspace(() => props.workspace);
  const folder = () => folderOf(wsTopic().data);
  // `Object.hasOwn`: the id comes from the card, so `constructor` must not find a function.
  const entry = () => {
    const snap = plugins().data;
    return snap && Object.hasOwn(snap.plugins, data().id) ? snap.plugins[data().id] : undefined;
  };
  const logo = () => entry()?.logo;
  const icon = () => entry()?.icon;
  const mark = () => entry()?.mark;
  // A rule's refusal, a missing card or plugin (by which: `NotFoundData`), a plugin that could not
  // start or another change under way are said by name; anything else in the shell's usual words.
  // An install card's `-32602` is the shell's own bug (answered before installing, or without the plan).
  const answer = createAnswer(
    () => props.card,
    (err) =>
      (data().install !== null ? installAnswerErrorText(err, data().name) : null) ??
      (err instanceof RpcFailure && OWN_WORDS.has(err.code)
        ? changeErrorText(err, { action: "card", plugin: data().id, workspaceName: props.workspaceName, nameOf: props.nameOf })
        : messageOf(err)),
  );
  const installer = createCardInstall({
    plugin: () => data().id,
    name: () => data().name,
    install: () => data().install,
    workspace: () => props.workspace,
    workspaceName: () => props.workspaceName,
    installed: () => entry() !== undefined,
    send: (a) => answer.send(a),
  });
  const working = () => answer.busy() || installer.busy();
  // The items left unticked, by plugin: the optional ones at first (wiki: Permissions and approval
  // levels › 3, Adding and updating). What stays unticked is not granted.
  // Kept under the card (keptCards.ts) as the person left them; a plugin or item the card no longer
  // names is dropped, the card's own defaults fill the rest.
  const key = () => cardKey(props.card);
  const defaults = (): Declined => ({
    [data().id]: defaultDeclined(data().requests),
    ...Object.fromEntries(data().requires.map((r) => [r.id, defaultDeclined(r.requests)])),
  });
  const declined = (): Declined => {
    const base = defaults();
    const kept = addPluginDeclined.get(key());
    if (kept === null) return base;
    return Object.fromEntries(Object.keys(base).map((id) => [id, kept[id] ?? base[id] ?? []]));
  };
  const toggleFor = (id: string) => (item: string, ticked: boolean) => {
    addPluginDeclined.set(key(), { ...declined(), [id]: toggled(declined()[id] ?? [], item, ticked) });
  };
  const add = () => {
    if (data().install !== null) installer.start();
    else void answer.send({ kind: "add-plugin", choice: "add", declined: answerDeclined(declined()) });
  };
  const { declining, setDeclining, reason, setReason } = keptDecline(props);
  forgetWhenSettled(props);
  const reasonId = createUniqueId();
  let reasonInput: HTMLInputElement | undefined;
  const openDecline = () => {
    setDeclining(true);
    queueMicrotask(() => reasonInput?.focus());
  };
  const decline = () => {
    const r = reason().trim();
    void answer.send(r === "" ? { kind: "add-plugin", choice: "decline" } : { kind: "add-plugin", choice: "decline", reason: r });
  };
  const titleId = createUniqueId();

  return (
    <fieldset class={cx(REQ, "min-inline-0 [&_.pgrant+.pgrant]:mbs-[2px]")} aria-labelledby={titleId} data-plugin={data().id}>
      <CardHead
        icon={
          <Show
            when={data().install !== null && entry() === undefined ? data().install : null}
            fallback={<PluginLogo plugin={data().id} name={data().name} logo={logo()} icon={icon()} mark={mark()} size="sm" />}
          >
            {(from) => <ListedLogo plugin={data().id} name={data().name} source={from().source} />}
          </Show>
        }
        badge={cardBadge("add-plugin")}
      >
        <span id={titleId}>
          Add the <b>{data().name}</b> plugin to {props.workspaceName}?
        </span>{" "}
        <span class={BADGE}>{data().version}</span>
      </CardHead>
      <Show when={data().description.trim()}>{(d) => <p class={LINE}>{d()}</p>}</Show>
      <p class={LINE}>
        <span class="text-muted">{cw("add.reason", { agent: asker() })}</span> “{data().reason}”
      </p>
      <Show
        when={data().install}
        fallback={
          <GrantRows
            data={data()}
            workspace={props.workspace}
            workspaceName={props.workspaceName}
            folder={folder()}
            declined={declined()}
            toggleFor={toggleFor}
          />
        }
      >
        {(from) => <InstallLines install={from()} />}
      </Show>
      {installer.view()}
      <div class={ACTIONS}>
        <Button tone="primary" disabled={working() || (data().install !== null && props.workspace === null)} data-action="add" onPress={add}>
          <Show when={installer.failed()} fallback={<>Add {data().name}</>}>Retry</Show>
        </Button>
        <Button
          emphasis="low"
          disabled={working()}
          aria-expanded={declining()}
          aria-controls={reasonId}
          data-action="decline-open"
          onPress={() => {
            if (declining()) setDeclining(false);
            else openDecline();
          }}
        >
          Decline…
        </Button>
      </div>
      <form
          class="flex flex-wrap items-center gap-2 [&_.ui-text-field]:flex-[1_1_12rem] [&_.ui-text-field]:px-[0.5rem] [&_.ui-text-field]:py-[0.3rem] [&_.ui-text-field]:text-xs"
          id={reasonId}
          hidden={!declining()}
          onSubmit={(e) => {
            e.preventDefault();
            decline();
          }}
        >
          <TextField
            ref={reasonInput}
            aria-label="Reason, optional"
            placeholder={cvt("card.reasonPlaceholder", { agent: next() })}
            maxLength={1000}
            value={reason()}
            onInput={(v) => { setReason(v); }}
          />
          <Button type="submit" disabled={working()} data-action="decline">
            Decline
          </Button>
        </form>
      <AnswerError error={answer.error()} />
    </fieldset>
  );
}

/** What an installed plugin's card lists: what it lends, what it asks for, and the plugins added with it. */
function GrantRows(props: {
  data: AddPluginRecord["data"];
  workspace: string | null;
  workspaceName: string;
  folder: string | null | undefined;
  declined: Declined;
  toggleFor: (id: string) => (item: string, ticked: boolean) => void;
}) {
  const data = () => props.data;
  return (
    <>
      <div
        class="flex flex-wrap items-center gap-1 text-xs [&_.ui-chip]:px-[0.5rem] [&_.ui-chip]:py-[0.05rem] [&_.ui-chip]:whitespace-normal [&_.ui-chip]:text-text"
        aria-label="What it lends"
      >
        <span class={LINE_MUTED}>It lends:</span>
        <For each={lendChips(data().lends)}>{(chip) => <Chip>{chip}</Chip>}</For>
      </div>
      <GrantList
        plugin={data().id}
        name={data().name}
        permissions={data().permissions}
        unusable={liveUnusable(unusableList(data().unusableHere), props.folder)}
        workspace={props.workspace}
        backend={backendOf(data().backend)}
        ui={data().ui}
        programFlags={programFlagsOf(data().programFlags)}
        hostFlags={hostFlagsOf(data().hostFlags)}
        requests={data().requests}
        tools={data().tools}
        declined={props.declined[data().id] ?? []}
        onToggle={props.toggleFor(data().id)}
        title="It asks for"
      />
      <Show when={data().requires.length > 0}>
        <p class={LINE}>
          {requiresSentence(data().requires.length, listWords(data().requires.map((r) => r.name)), props.workspaceName)}
        </p>
        <For each={data().requires}>
          {(r) => (
            <GrantList
              plugin={r.id}
              name={r.name}
              permissions={r.permissions}
              unusable={liveUnusable(unusableList(r.unusableHere), props.folder)}
              workspace={props.workspace}
              backend={backendOf(r.backend)}
              ui={r.ui}
              programFlags={programFlagsOf(r.programFlags)}
              hostFlags={hostFlagsOf(r.hostFlags)}
              requests={r.requests}
              tools={r.tools}
              declined={props.declined[r.id] ?? []}
              onToggle={props.toggleFor(r.id)}
              title={<>{r.name} <span class={BADGE}>{r.version}</span> <span class={LINE_MUTED}>added with it</span></>}
            />
          )}
        </For>
      </Show>
      <span class={LINE_MUTED}>
        Adding it grants what is ticked, in {props.workspaceName} only. What you leave unticked is asked for, or refused, by the
        agent's approval level when a tool needs it.
      </span>
    </>
  );
}
