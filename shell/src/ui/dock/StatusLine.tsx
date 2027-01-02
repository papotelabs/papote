// The status line: the open conversation's header's second row (mockups: conversation/header-redo,
// "Status line"). In this order, which is the DOM's and so the Tab order: the state in words, the
// agent chip with the agent's avatar inside it (its panel as before), the working-folder chip, the
// tags from 48rem, and the usage meter at the end, which opens Details. One line of whole items at
// every width: what does not fit leaves whole (headFit.tsx). A hidden automated run shows its
// agent and model as words in the chip's place, and no folder chip.
//
// The state, the agent chip and the folder chip are the conversation list's pieces too.

import type { Conversation } from "@bindings/Conversation";
import type { PlanUsage } from "@bindings/PlanUsage";
import { Show, createSignal } from "solid-js";
import { chooseFor } from "../../state/choices";
import { compacting } from "../../state/conversationCompact";
import { waitsForPlace } from "../../state/format";
import { hdt } from "../../state/headStrings";
import { sharedFolderNote } from "../../state/sharedFolder";
import { AgentChip } from "./AgentChip";
import { RunAgent } from "./AutomatedRun";
import { StateChip } from "./StateChip";
import { TagList } from "./TagList";
import { UsageMeter } from "./UsageMeter";
import { WorkingFolderChip } from "./WorkingFolderChip";
import { HeadFitProvider, createHeadFit } from "./headFit";
import { taskUnsent } from "./suggestion";
import * as H from "./headLook";

export function StatusLine(props: {
  conversation: Conversation;
  /** The header it is in: its width says which parts may come back. */
  head: HTMLElement | undefined;
  /** A change of the chip would make the next model call reread the messages in full. */
  hasMessages: boolean;
  /** The plan's usage for the chip's panel (an outside agent's), as AgentChip takes it. */
  plan: PlanUsage | null | undefined;
}) {
  const c = () => props.conversation;
  const [row, setRow] = createSignal<HTMLDivElement>();
  const fit = createHeadFit(() => props.head, row);
  return (
    <HeadFitProvider value={fit.shows}>
      <div class={H.HEAD_ROW} ref={setRow} role="group" aria-label={hdt("row.label")} data-status-line="" data-fit-level={fit.level()}>
        <StateChip state={c().state} compacting={compacting(c().id)} unsent={taskUnsent(c())} waiting={waitsForPlace(c())} />
        <Show when={!c().automation} fallback={<RunAgent conversation={c()} />}>
          <AgentChip
            value={c()}
            workspace={c().workspace}
            panelId={`pame-${c().id}`}
            hasMessages={props.hasMessages}
            conversation={c()}
            plan={props.plan}
            onChoose={(choice) => chooseFor(c().id, choice)}
          />
          <Show when={c().workingFolder}>
            {(folder) => <WorkingFolderChip folder={folder()} panelId={`wf-${c().id}`} workspace={c().workspace} note={sharedFolderNote(c())} />}
          </Show>
        </Show>
        <Show when={fit.shows("tags")}>
          <TagList class={H.HEAD_TAGS} conversation={c()} />
        </Show>
        <UsageMeter conversation={c()} />
      </div>
    </HeadFitProvider>
  );
}

/** The status line's place while the conversation loads: blank pills, so the head keeps its height. */
export function StatusLineLoading() {
  return (
    <div class={H.HEAD_ROW_LOADING} aria-hidden="true" data-status-line="loading">
      <span class={H.SKELETON_STATE} />
      <span class={H.SKELETON_CHIP} />
    </div>
  );
}
