// One open conversation: its header, its messages and cards in time order, and the composer.
// The same in a workspace's panel and on Home's, whose conversation may be outside any
// workspace (`workspace: null`): its header says so and its menu offers to move it into one. Its
// messages and its composer are views a power plugin may replace or wrap (Replaceable). It is
// read from `conversation/<id>` alone, so one no list holds opens too: a hidden automated run,
// which is drawn read only under its banner (AutomatedRun.tsx).

import type { Message } from "@bindings/Message";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import type { Workspace } from "@bindings/Workspace";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { NotFound, namesNothing } from "../brand/NotFound";
import { et, failedLine } from "../../state/emptyStrings";
import { agentsOf, chooseFor, choices } from "../../state/choices";
import { kindOf, liveSession } from "../../state/outside";
import { knownConversation, useConversation, workspaces } from "../../state/client";
import { resultsByCall } from "../../state/command";
import { declinedCalls } from "../../state/toolSteps";
import { DeclinedContext } from "./declinedContext";
import { ToolNamesProvider } from "./toolNames";
import { timeline, waitsForPlace } from "../../state/format";
import { createPromptViews } from "../../state/promptSources";
import { CostAndContext } from "./CostAndContext";
import { titleOrUntitled } from "../../state/conversationStrings";
import { agentLabel } from "../../state/pame";
import { AskerContext } from "../cards/askerContext";
import { doneLines, lastTurn, liveTurn, turnHeads, waitOf } from "../../state/turn";
import { processLimitHref } from "../../state/claudeSettings";
import { hiddenByFold } from "../../state/agentCall";
import { nestedRunsOf, type NestedRun } from "../../state/nestedRuns";
import { messageCountText, tt } from "../../state/turnStrings";
import { fragment, navigate, withConversation } from "../../state/router";
import { AgentAvatar } from "../brand/Avatar";
import { Loader } from "../brand/Loader";
import { CardView } from "../cards/CardView";
import { Replaceable } from "../plugins/Replaceable";
import { anchorToasts } from "../frame/toastAnchor";
import { AgentChip } from "./AgentChip";
import { RunAgent, RunBanner } from "./AutomatedRun";
import { WorkingFolderChip } from "./WorkingFolderChip";
import { Composer } from "./Composer";
import { ReviewPanel } from "./ReviewPanel";
import { preparedReview, taskUnsent } from "./suggestion";
import { sharedFolderNote } from "../../state/sharedFolder";
import { ConversationMenu } from "./ConversationMenu";
import { StateChip } from "./Dock";
import { LinkScopeProvider } from "../links/LinkScope";
import { FenceWorkspaceContext } from "../lib/diagrams/fenceWorkspace";
import { MessageView } from "./MessageView";
import type { ToolsView } from "./ToolGroup";
import { layoutTools, type Unit, type UnitKind } from "../../state/toolGroups";
import { CompactedHere } from "./CompactedHere";
import { ToolChangeLine } from "./ToolChangeLine";
import { withToolLines } from "../../state/conversationTools";
import { Veiled } from "./CompactingVeil";
import { compacting } from "../../state/conversationCompact";
import { RunLines } from "./ProviderNotes";
import { QueuedMessages } from "./QueuedMessages";
import { EDGE, ScrollEnds, createFollowEnd, keepPlace, type FollowEnd } from "./ScrollEnds";
import { MESSAGES_FRAME } from "./endsLook";
import { createProgressiveTail } from "./progressiveTail";
import { presentMessages, queuedOf, recordedIds } from "../../state/queued";
import { StopButton } from "./StopButton";
import { TagList } from "./TagList";
import { WaitLine, type TurnView } from "./TurnLines";
import { IconButton } from "../lib";
import { cx } from "../lib/native";
import * as L from "./look";
import { FORM_ERROR, VIEW_ERROR } from "../look";

/** `frame` is the panel's workspace; null on Home. */
/** `full`: it opens in the page of Home's full view, `/conversations`, whose menu has no link to itself. */
export function ConversationView(props: { id: string; frame: Workspace | null; full: boolean }) {
  const topic = useConversation(() => props.id);
  const back = () => { navigate(withConversation(null)); };
  // Keyed on the id: another conversation gets its own messages list, so it opens at its end
  // and follows it afresh, whatever the previous one's scroll and following were.
  return (
    <Show when={props.id} keyed>
    <Switch>
      <Match when={topic().status === "error"}>
        <section class={L.CV} aria-label="Conversation">
          <Head title="Conversation" onBack={back} />
          {/* No such conversation: the neutral not-found state; a read that failed stays a danger notice. */}
          <Show
            when={namesNothing(topic().errorCode)}
            fallback={<div class={VIEW_ERROR} role="alert" data-view-error="conversation">{failedLine("failed.conversation", topic().error)}</div>}
          >
            <NotFound area="pane" level={3} title={et("notFound.conversation")} line={et("notFound.conversationLine")} action={et("notFound.list")} onAction={back} name="conversation" />
          </Show>
        </section>
      </Match>
      <Match when={topic().data}>
        {(data) => <Opened snapshot={data()} frame={props.frame} full={props.full} onBack={back} />}
      </Match>
      <Match when={true}>
        <section class={L.CV} aria-label="Conversation" aria-busy="true">
          <Head title="Loading…" onBack={back} />
          <output class={L.OPENING} data-conversation-opening>
            <Loader size={40} decorative />
            <p class={L.OPENING_TEXT}>{tt("opening")}</p>
            <Show when={knownConversation(props.id)}>
              {(c) => <p class={L.OPENING_COUNT} data-opening-count>{messageCountText(c().messageCount)}</p>}
            </Show>
          </output>
        </section>
      </Match>
    </Switch>
    </Show>
  );
}

/** How a block groups with its neighbours in a run of tool calls. */
function unitKindOf(b: Message["blocks"][number], runningCall: string | null): UnitKind {
  if (b.type === "toolCall") return b.id === runningCall ? "other" : "call";
  const empty = b.type === "text" && b.text.trim() === "";
  return b.type === "thinking" || b.type === "redactedThinking" || empty ? "soft" : "other";
}

/** The header: ←, the agent's avatar (a blank tile while it loads), the title over the chip and meta line and the tags' line, then the buttons. */
function Head(props: { title: string; agent?: string; workspace?: string | null; chip?: JSX.Element; meta?: JSX.Element; tags?: JSX.Element; children?: JSX.Element; onBack: () => void; ref?: (el: HTMLDivElement) => void }) {
  return (
    <div class={L.CONVO_HEAD} ref={(el) => { anchorToasts(el); props.ref?.(el); }} data-conversation-head="">
      <IconButton icon="arrow-left" label="Back to the list" class="back-btn" data-action="back-to-list" onPress={() => { props.onBack(); }} />
      <Show when={props.agent} fallback={<span class={L.FACE_PENDING} aria-hidden="true" />}>
        {(agent) => <AgentAvatar name={agent()} workspace={props.workspace} size={24} />}
      </Show>
      <div class={L.CV_ID}>
        <h2 class={L.CONVO_TITLE}><span class={L.CONVO_TITLE_TEXT}>{props.title}</span></h2>
        <Show when={props.chip || props.meta}>
          <div class={L.CV_SUB}>
            {props.chip}
            <Show when={props.meta}><span class={L.CV_META}>{props.meta}</span></Show>
          </div>
        </Show>
        {props.tags}
      </div>
      {props.children}
    </div>
  );
}

function Opened(props: { snapshot: ConversationSnapshot; frame: Workspace | null; full: boolean; onBack: () => void }) {
  const conv = () => props.snapshot.conversation;
  /** A hidden automated run (AutomatedRun.tsx): read only, so no composer, no Stop, no ⋯ menu and no chip to choose from. */
  const run = () => conv().automation;
  // The workspace whose plugins draw the fences of its messages, on any address (null: none).
  const conversationWorkspace = () => conv().workspace;
  /** The workspace it lives in: the frame's own record when it is the frame's, else Home's list. */
  const home = createMemo((): Workspace | null => {
    const slug = conv().workspace;
    if (slug === null) return null;
    return props.frame?.slug === slug ? props.frame : workspaces.list.find((w) => w.slug === slug) ?? null;
  });
  // Which keys exist and each one's status, never its text: streamed text does not recompute the
  // order. A message gone (`null`: read or taken back from the queue) or still queued is not in it.
  const recorded = createMemo(() => recordedIds(props.snapshot.messages));
  // The tool changes (`t:<index>` in `toolChanges`) go between them by time.
  const items = createMemo(() => withToolLines(timeline(recorded(), Object.keys(props.snapshot.cards)), conv().toolChanges));
  /** The person's queued messages, drawn after the turn's content until the agent reads them. */
  const queued = createMemo(() => queuedOf(props.snapshot.messages));
  /** Whether a change of the chip would make the next model call, a running turn's too, reread messages in full. */
  const hasMessages = createMemo(() => recorded().length > 0);
  // The results of tool calls, by call: reads each message's role, and the blocks of tool messages
  // only, so text streaming into the agent's message does not recompute it.
  const results = createMemo(() => resultsByCall(presentMessages(props.snapshot.messages)));
  const resultOf = (call: string) => results().get(call);
  /** The calls whose card the person declined: their steps say Declined, not failed (state/toolSteps.ts). */
  const declined = createMemo(() => declinedCalls(Object.values(props.snapshot.cards)));
  const declinedOf = (call: string) => declined().has(call);
  const turn = createTurnView(() => props.snapshot, items, (call) => results().has(call));
  /** The instructions each reply's model call was given, and what changed from the call before (PromptSourcesButton.tsx). */
  const promptOf = createPromptViews(() => props.snapshot.messages, () => props.snapshot.turns, items);
  // Tool calls in a row, folded into one group, across replies and around their text. Reads each
  // message's role, status and block types; the text of complete replies only (an empty one is
  // folded), so streaming does not recompute it.
  const layout = createMemo(() => {
    const live = turn.live();
    const runningCall = live.kind === "tool" ? live.call : null;
    const compacted = new Set((conv().compactions ?? []).map((c) => c.upTo));
    const units: Unit[] = [];
    for (const key of items()) {
      const m = key.startsWith("m:") ? props.snapshot.messages[key.slice(2)] : undefined;
      if (m?.role === "tool") { units.push({ message: null, block: 0, kind: "silent" }); continue; }
      if (m?.role !== "assistant" || m.status !== "complete" || compacted.has(m.id)) {
        units.push({ message: null, block: 0, kind: "other" });
        continue;
      }
      m.blocks.forEach((b, block) => {
        units.push({ message: m.id, block, kind: unitKindOf(b, runningCall) });
      });
    }
    return layoutTools(units);
  });
  /** The nested runs (`papote.call_agent`), by turn: drawn set in, under a line naming them. */
  const nestedRuns = createMemo(() => nestedRunsOf(props.snapshot.turns, conv().agent));
  const turnOfItem = (key: string): string | undefined =>
    key.startsWith("m:") ? props.snapshot.messages[key.slice(2)]?.turnId : props.snapshot.cards[key.slice(2)]?.turnId;
  /** An item of a nested run the person folded away from its `agent-call` card (never one that waits for an answer). */
  const foldedAway = (key: string): boolean => {
    const id = turnOfItem(key);
    if (id === undefined || !nestedRuns().has(id)) return false;
    return hiddenByFold(id, key.startsWith("k:") && props.snapshot.cards[key.slice(2)]?.status === "pending");
  };
  /** The timeline less the replies folded whole into a group drawn earlier, and the runs folded away. */
  const shown = createMemo(() =>
    items().filter((key) => !(key.startsWith("m:") && layout().hidden.has(key.slice(2))) && !foldedAway(key)),
  );
  /** A tool result's message: MessageView draws nothing for it, so it gets no nested run's frame either. */
  const isToolMessage = (key: string): boolean => key.startsWith("m:") && props.snapshot.messages[key.slice(2)]?.role === "tool";
  /** The nested run an item is framed in: none for a tool result, whose empty frame would add a gap. */
  const runOfItem = (key: string): NestedRun | undefined => {
    if (isToolMessage(key)) return undefined;
    const id = turnOfItem(key);
    return id === undefined ? undefined : nestedRuns().get(id);
  };
  /** The first shown item of each nested run, which carries its line. */
  const nestedHeads = createMemo(() => {
    const seen = new Set<string>();
    const heads = new Set<string>();
    if (nestedRuns().size === 0) return heads;
    for (const key of shown()) {
      const id = turnOfItem(key);
      if (id !== undefined && nestedRuns().has(id) && !seen.has(id) && !isToolMessage(key)) {
        seen.add(id);
        heads.add(key);
      }
    }
    return heads;
  });
  const label = (agent: string) => agentLabel(agent, agentsOf(conv().workspace));
  /** A nested run's replies carry its agent's name, not the conversation's. */
  const turnOfRun = (run: NestedRun): TurnView => ({ ...turn, agent: () => label(run.agent) });
  const tools: ToolsView = {
    parts: (message) => layout().parts.get(message),
    members: (key) => layout().groups.get(key),
    hidden: (message) => layout().hidden.has(message),
  };
  /** The plan's usage for the chip's panel: on an outside agent only (null until it reports one). */
  const plan = () => (kindOf(choices.options, conv().provider) === "outside-agent" ? liveSession(conv())?.plan ?? null : undefined);
  /** A failed Stop, or a failed item of the ⋯ menu (Mark done, End, Reopen, Delete…), under the head. */
  const [actionError, setActionError] = createSignal<string | null>(null);
  const [head, setHead] = createSignal<HTMLDivElement>();
  let list: HTMLDivElement | undefined;
  // Follow the end while text streams in, unless the person scrolled up to read (ScrollEnds.tsx).
  const follow = createFollowEnd(() => list);
  // The newest messages are drawn first and the older ones after, in idle chunks.
  const tail = createProgressiveTail(shown);
  /** Go to the top lands at the real top: the older messages are mounted first. */
  const followWithAll: FollowEnd = { ...follow, toTop: () => { tail.showAll(); follow.toTop(); } };
  // Someone scrolling up to older messages should not wait for the chunks.
  const onListScroll = () => { if (list && list.scrollTop < EDGE) tail.showAll(); };
  // The first time the person scrolls themself, mount the rest at once, before the list moves. A scroll
  // up stops following the end, so no pin holds the view: keepPlace keeps what they read in place,
  // without relying on the browser's scroll anchoring, which WebKit webviews may lack.
  let allShown = false;
  const onListInput = () => { if (!allShown) { allShown = true; keepPlace(list, tail.showAll); } };

  // `/c/<id>#m_…` lands here with the message id as fragment: bring it into view once.
  createEffect(on(fragment, (target) => {
    if (!target.startsWith("m_")) return;
    tail.showAll();
    requestAnimationFrame(() => {
      const el = document.getElementById(target);
      // A message folded into a tool group: open the group so it can be seen.
      const folded = el?.closest("details");
      if (folded) folded.open = true;
      if (el) { follow.unstick(); el.scrollIntoView({ block: "center" }); el.focus({ preventScroll: true }); }
    });
  }));

  const asker = createMemo(() => agentLabel(conv().agent, agentsOf(conv().workspace)));
  /** The review of what an agent prepared, while its task is unsent (ReviewPanel.tsx). */
  const review = () => preparedReview(conv());

  return (
    <section class={L.CV} id="cv-open" aria-label={titleOrUntitled(conv().title)} data-conversation={conv().id}>
      <Head
        title={titleOrUntitled(conv().title)}
        agent={conv().agent}
        workspace={conv().workspace}
        chip={
          <Show when={!run()} fallback={<RunAgent conversation={conv()} />}>
            <AgentChip
              value={conv()}
              workspace={conv().workspace}
              panelId={`pame-${conv().id}`}
              noAvatar
              hasMessages={hasMessages()}
              conversation={conv()}
              plan={plan()}
              onChoose={(choice) => chooseFor(conv().id, choice)}
            />
            <Show when={conv().workingFolder}>
              {(folder) => (
                <WorkingFolderChip folder={folder()} panelId={`wf-${conv().id}`} workspace={conv().workspace} note={sharedFolderNote(conv())} />
              )}
            </Show>
          </Show>
        }
        meta={<CostAndContext conversation={conv()} />}
        tags={<TagList class={L.CV_TAGS} conversation={conv()} />}
        onBack={props.onBack}
        ref={setHead}
      >
        <StateChip state={conv().state} compacting={compacting(conv().id)} unsent={taskUnsent(conv())} waiting={waitsForPlace(conv())} />
        <Show when={!run()}>
          <StopButton conversation={conv()} onError={setActionError} />
          <ConversationMenu
            conversation={conv()}
            frame={props.frame?.slug ?? null}
            full={props.full}
            onBack={props.onBack}
            onError={setActionError}
            head={head()}
          />
        </Show>
      </Head>
      <Show when={run()}>{(r) => <RunBanner conversation={conv()} run={r()} />}</Show>
      <RunLines conversation={conv()} />
      <Show when={actionError()}>
        {(m) => <><p class={cx(FORM_ERROR, L.STOP_ERROR)} role="alert" data-stop-error>{m()}</p><InvestigateError surface="conversation-panel" area="Stop button" message={m()} /></>}
      </Show>
      <AskerContext.Provider value={asker}>
      {/* The messages and the composer, under the veil while the conversation is compacted; the head above stays out of it. */}
      <Veiled
        conversation={conv().id}
        tokens={conv().contextTokens}
        messages={
      <Replaceable id="conversation.transcript">
      <div class={review() ? L.MESSAGES_AWAY : MESSAGES_FRAME}>
      <div class={L.MESSAGES} ref={list} role="region" aria-label="Messages" tabindex="0" onScroll={onListScroll} onWheel={onListInput} onTouchStart={onListInput} onPointerDown={onListInput} onKeyDown={onListInput}>
        <Show when={items().length === 0 && !run()}>
          <span class={L.SYSLINE}>Nothing yet: write the first message below.</span>
        </Show>
        <LinkScopeProvider workspace={conv().workspace} conversation={conv().id}>
         <FenceWorkspaceContext.Provider value={conversationWorkspace}>
         <DeclinedContext.Provider value={declinedOf}>
         <ToolNamesProvider workspace={conv().workspace}>
          <For each={tail.shown()}>

            {(key) => {
              const item = (run: NestedRun | undefined) => (
                <Switch>
                  <Match when={key.startsWith("m:") && props.snapshot.messages[key.slice(2)]}>
                    {(m) => (
                      <>
                        <MessageView
                          message={m()}
                          resultOf={resultOf}
                          turn={run ? turnOfRun(run) : turn}
                          tools={tools}
                          messageOf={(id) => props.snapshot.messages[id]}
                          task={run ? label(run.caller) : undefined}
                          prompt={promptOf}
                        />
                        <For each={(conv().compactions ?? []).filter((c) => c.upTo === m().id)}>
                          {(c) => <CompactedHere compaction={c} />}
                        </For>
                      </>
                    )}
                  </Match>
                  <Match when={key.startsWith("k:") && props.snapshot.cards[key.slice(2)]}>
                    {(c) => <CardView card={c()} settings={home()?.settings ?? null} workspace={conv().workspace} turns={props.snapshot.turns} />}
                  </Match>
                  <Match when={key.startsWith("t:") && conv().toolChanges?.[Number(key.slice(2))]}>
                    {(c) => <ToolChangeLine change={c()} agentName={label} />}
                  </Match>
                </Switch>
              );
              return (
                <Show when={runOfItem(key)} fallback={item(undefined)}>
                  {(run) => (
                    <div class={L.NESTED} style={{ "--nest": String(Math.min(run().depth, 3)) }} data-nested-turn={turnOfItem(key)}>
                      <Show when={nestedHeads().has(key)}>
                        <p class={L.NESTED_HEAD} data-nested-head>{tt("nested.head", { agent: label(run().agent), caller: label(run().caller) })}</p>
                      </Show>
                      {item(run())}
                    </div>
                  )}
                </Show>
              );
            }}
          </For>
          <Show when={pendingReply(turn)}>
            {(l) => (
              <div class={L.MSG_AGENT} data-turn-pending>
                <div class={L.MSG_BODY}><WaitLine turn={turn} wait={l()} /></div>
              </div>
            )}
          </Show>
          <QueuedMessages conversation={conv()} queued={queued()} agent={asker()} />
         </ToolNamesProvider>
         </DeclinedContext.Provider>
         </FenceWorkspaceContext.Provider>
        </LinkScopeProvider>
      </div>
      <ScrollEnds follow={followWithAll} list={() => list} />
      </div>
      </Replaceable>
        }
        composer={
      // A hidden automated run is read only: no composer. An agent prepared it and its task is
      // unsent: the review stands in the messages' and the composer's place.
      <Show when={!run()}>
        <Show
          when={review()}
          fallback={<Replaceable id="conversation.composer"><Composer conversation={conv()} onBack={props.onBack} /></Replaceable>}
        >
          {(r) => <ReviewPanel conversation={conv()} review={r()} frame={props.frame?.slug ?? null} workspaceFolder={home()?.folder ?? null} />}
        </Show>
      </Show>
        }
      />
      </AskerContext.Provider>
    </section>
  );
}

/**
 * Where the conversation's turns stand, for its messages (TurnLines.tsx): the first reply of each
 * turn, the live turn's place and state, and how long each completed turn took (its record in
 * `turns`, so a reload says it too). None of it reads streamed text, so tokens coming in do not rerun it.
 */
function createTurnView(snapshot: () => ConversationSnapshot, items: () => readonly string[], hasResult: (call: string) => boolean): TurnView {
  const ordered = createMemo(() => {
    const out: Message[] = [];
    for (const key of items()) {
      const m = key.startsWith("m:") ? snapshot().messages[key.slice(2)] : undefined;
      if (m) out.push(m);
    }
    return out;
  });
  const heads = createMemo(() => turnHeads(ordered()));
  const failedTurns = createMemo(() => {
    const out = new Set<string>();
    for (const c of Object.values(snapshot().cards)) if (c.kind === "turn-failed" && c.owner === "papote") out.add(c.turnId);
    return out;
  });
  const current = createMemo(() => lastTurn(ordered()));
  const working = () => snapshot().conversation.state === "working";
  const live = createMemo(() => {
    const t = current();
    const id = t[0]?.turnId;
    return liveTurn(t, {
      working: working(),
      failed: id !== undefined && failedTurns().has(id),
      hasResult,
      startedAt: id === undefined ? null : snapshot().turns[id]?.startedAt ?? null,
      placeSince: snapshot().conversation.waitingForPlaceSince ?? null,
    });
  });
  const done = createMemo(() => doneLines(ordered(), snapshot().turns));
  return {
    agent: () => agentLabel(snapshot().conversation.agent, agentsOf(snapshot().conversation.workspace)),
    isHead: (id) => heads().has(id),
    live,
    done: (id) => done().get(id),
    limitHref: () => processLimitHref(snapshot().conversation.workspace),
  };
}

/** The live turn's wait, when its reply has no message yet: drawn after the person's message. */
function pendingReply(turn: TurnView) {
  const l = waitOf(turn.live());
  return l?.at === null ? l : false;
}
