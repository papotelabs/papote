// A conversation list row's content, inside the list's row (SelectList), in the open
// conversation's header's order (mockup: conversations/list-redo/1, State-first rows):
//   1. the agent's avatar, the title (two lines at most), the time at the end;
//   2. the state in words, under the title; the agent ("prepared: name" in its place for one
//      started from a preset), the model when it fits whole, the working folder's icon; at the
//      end, a parent's fold toggle, then the cost;
//   3. when there are any, the tags and the plugins' pills, one line.
// The effort and the approval level are in the row's tooltip, and so is the cost, which leaves the
// line under 22rem (listLook.ts). The narrow rules read the panel's width (CSS container queries):
// no row measures itself.

import type { Conversation } from "@bindings/Conversation";
import { For, Show } from "solid-js";
import { agentsOf, choices } from "../../state/choices";
import { compacting } from "../../state/conversationCompact";
import { foldText } from "../../state/conversationListStrings";
import { rowMeta, rowMetaParts } from "../../state/conversationRowMeta";
import { titleOrUntitled } from "../../state/conversationStrings";
import { MAX_INDENT, foldedConversations, toggleConversationFold, type TreePlace } from "../../state/conversationTree";
import { STATE_LABEL, formatWhen, waitsForPlace } from "../../state/format";
import { conversationCostText } from "../../state/planCost";
import { hdt } from "../../state/headStrings";
import { levelNameIn } from "../../state/levels";
import { costEstimated } from "../../state/outside";
import { agentLabel } from "../../state/pame";
import { presetTitleOf } from "../../state/prepared";
import { prt } from "../../state/preparedStrings";
import { sharesFolder } from "../../state/sharedFolder";
import { AgentAvatar } from "../brand/Avatar";
import { scv } from "../../state/secretConvStrings";
import { Badge, Chip } from "../lib";
import { MIRROR_RTL } from "../lib/look";
import { CostEstimate } from "./ProviderNotes";
import { MetaPills } from "./MetaPills";
import { StateChip } from "./StateChip";
import { TagList } from "./TagList";
import { taskUnsent } from "./suggestion";
import { FolderMark } from "./WorkingFolderChip";
import * as L from "./listLook";

/**
 * A nested row is indented one step a level and draws the guide line of each level above it.
 * `focused`: the row is the list's tab stop, so its fold toggle is one too (Tab from the row), and
 * no other row's is. `needsYouBelow`: how many rows nested below it need an answer, which its
 * toggle shows while folded.
 */
export function ConversationRow(props: {
  conversation: Conversation;
  place?: TreePlace;
  parent?: Conversation;
  needsYouBelow?: number;
  focused?: boolean;
  onPickTag?: (tag: string) => void;
}) {
  const c = () => props.conversation;
  const depth = () => Math.min(props.place?.depth ?? 0, MAX_INDENT);
  const children = () => props.place?.children ?? 0;
  /** Every row below it, at any level: what its toggle hides, so what the toggle counts. */
  const below = () => props.place?.descendants ?? children();
  const folded = () => foldedConversations().has(c().id);
  /** Folded over rows that need an answer: the toggle says so, in the needs-you tone. */
  const hidesNeeds = () => (folded() ? props.needsYouBelow ?? 0 : 0);
  /** Each guide line's place from the row's start, nearest level first. */
  const guides = () => Array.from({ length: depth() }, (_, level) => L.CROW_GUIDE_REM - (level + 1) * L.CROW_STEP_REM);
  const agents = () => agentsOf(c().workspace);
  /** Who started or prepared it, when the parent is listed: the tooltip says it, and screen readers read it. */
  const origin = () => {
    const by = c().preparedBy;
    if (by === undefined || props.parent === undefined) return undefined;
    return `${by.started === true ? "Started" : "Prepared"} by ${agentLabel(by.agent, agents())}`;
  };
  const nested = () => (props.place?.parent === undefined || props.parent === undefined ? undefined : `nested under ${titleOrUntitled(props.parent.title)}`);
  const levelName = (id: string) => levelNameIn(c().workspace, id);
  /** The agent and the model, as the line shows them. */
  const who = () => rowMetaParts(c(), choices.options, levelName, agents());
  const cost = () => conversationCostText(c());
  /** "prepared: name" for a conversation started from a preset. */
  const prepared = () => {
    const title = presetTitleOf(c());
    return title === undefined ? undefined : prt("row.prepared", { title });
  };
  /** Whatever the line leaves out: who started it, the preset, the agent, model, effort, approval level and folder, the cost. */
  const tooltip = () => {
    const spend = hdt(costEstimated(choices.options, c()) ? "meter.costEstimate" : "meter.cost", { cost: cost() });
    return [origin(), prepared(), rowMeta(c(), choices.options, levelName, agents()), spend].filter((line) => line !== undefined).join("\n");
  };
  const pills = () => c().tags.length > 0 || (c().meta?.length ?? 0) > 0;
  /** A click on the toggle is the toggle's alone: it neither selects nor opens the row. */
  const keep = (e: Event) => { e.stopPropagation(); };
  return (
    <span
      class={L.CROW}
      data-conversation={c().id}
      data-state={c().state}
      data-secret={c().secret === true ? "" : undefined}
      data-depth={depth() > 0 ? depth() : undefined}
      title={tooltip()}
      style={depth() > 0 ? { "margin-inline-start": `${String(depth() * L.CROW_STEP_REM)}rem` } : undefined}
    >
      <For each={guides()}>
        {(at) => <span class={L.CROW_GUIDE} data-part="tree-guide" aria-hidden="true" style={{ "inset-inline-start": `${String(at)}rem` }} />}
      </For>
      <Show when={origin()}>
        {(text) => <span class="sr-only" data-part="conversation-origin">{text()}{nested() === undefined ? "" : `, ${nested() ?? ""}`}. </span>}
      </Show>
      <AgentAvatar name={c().agent} workspace={c().workspace} size={24} class="mbs-[1px]" />
      <span class={L.CROW_MAIN}>
        <span class={L.CROW_TOP}>
          <Show when={c().secret === true}>
            {/* The lock and the warning tone: kept in memory only (state/secretConversation.ts). A child of a listed parent says so. */}
            <span class="flex-none" data-part="secret-badge">
              <Badge icon="lock" tone="warning" title={scv("note")}>{scv(props.parent === undefined ? "badge" : "badge.child")}</Badge>
            </span>
          </Show>
          <span class={c().state === "ended" ? L.CROW_TITLE_ENDED : L.CROW_TITLE}>{titleOrUntitled(c().title)}</span>
          <span class={L.CROW_WHEN}>{formatWhen(c().updatedAt)}</span>
        </span>
        <span class={L.CROW_LINE} data-part="row-line">
          <StateChip state={c().state} compacting={compacting(c().id)} unsent={taskUnsent(c())} waiting={waitsForPlace(c())} />
          <span class={L.CROW_WHO} data-part="row-who">
            {/* Started from a preset: its name stands for the agent, which the tooltip keeps. */}
            <Show when={prepared()} fallback={<span class={L.CROW_AGENT} data-part="row-agent">{who()[0]}</span>}>
              {(text) => <span class={L.CROW_AGENT} data-part="row-prepared">{text()}</span>}
            </Show>
            <Show when={who()[1]}>{(model) => <span class={L.CROW_MODEL} data-part="row-model">· {model()}</span>}</Show>
          </span>
          <Show when={c().workingFolder}>
            {(folder) => <FolderMark folder={folder()} shared={sharesFolder(c())} class={L.CROW_FOLDER} />}
          </Show>
          <span class={L.CROW_GAP} />
          <Show when={children() > 0}>
            <span class={L.CROW_FOLD} role="presentation" onClick={keep} onDblClick={keep}>
              <Chip
                tone={hidesNeeds() > 0 ? "danger" : "primary"}
                aria-label={foldText(below(), folded(), hidesNeeds())}
                title={foldText(below(), folded(), hidesNeeds())}
                aria-expanded={!folded()}
                tabIndex={props.focused === true ? 0 : -1}
                data-action="toggle-children"
                data-needs-you={hidesNeeds() > 0 ? hidesNeeds() : undefined}
                onPress={() => { toggleConversationFold(c().id); }}
              >
                <span class={folded() ? MIRROR_RTL : undefined} aria-hidden="true">{folded() ? "▸" : "▾"}</span>
                <span data-part="children-count">{below()}</span>
                <Show when={hidesNeeds() > 0}>
                  <span aria-hidden="true" data-part="children-needs-you">{STATE_LABEL["needs-you"].mark}</span>
                </Show>
              </Chip>
            </span>
          </Show>
          <span class={L.COST} data-part="row-cost">{cost()}<CostEstimate conversation={c()} /></span>
        </span>
        <Show when={pills()}>
          <span class={L.CROW_PILLS} data-part="row-pills">
            <TagList conversation={c()} class="contents" onPick={props.onPickTag} />
            <MetaPills conversation={c()} class="contents" />
          </span>
        </Show>
      </span>
    </span>
  );
}
