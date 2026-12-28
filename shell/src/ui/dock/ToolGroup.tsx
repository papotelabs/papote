// Tool calls in a row, folded into one disclosure, closed at first (state/toolGroups.ts). It is drawn
// by the reply its first call is in, where that call stands; its calls may run on into later replies.
// Its summary says how many calls, which tools (in words) how many times, how many failed, and
// apart from those how many raised a card the person declined (state/toolSteps.ts). Opened, each
// block is drawn as it would be alone. A later reply folded whole is not drawn itself: the group
// keeps its anchor (so a link to it lands here) and, after the group, the done or wait line it ends with.
// Such a reply whose instructions changed (state/promptSources.ts) would lose its "Instructions
// changed": closed, the group shows it above its summary, for the first such reply; opened, each
// such reply shows its own above its blocks, and the group's goes.

import type { Message } from "@bindings/Message";
import { For, Show, createMemo, createSignal } from "solid-js";
import type { ToolResult } from "../../state/command";
import { toolWords } from "../../state/format";
import { foldedChanges, type PromptView } from "../../state/promptSources";
import { groupState, summarize, toolsText, type Member } from "../../state/toolGroups";
import { tt } from "../../state/turnStrings";
import { BlockView, STEP_GLYPH, STEP_WORDS, stepState } from "./Blocks";
import { useDeclined } from "./declinedContext";
import { PromptSourcesButton } from "./PromptSourcesButton";
import { DoneTail, WaitLine, type TurnView } from "./TurnLines";
import { waitOf } from "../../state/turn";
import * as L from "./look";

/** Which blocks are folded into tool groups, read from the conversation's layout. */
export interface ToolsView {
  /** A reply's parts, when some of its blocks are folded: `b:<i>` its own blocks, a group's key. */
  parts: (message: string) => string[] | undefined;
  /** A group's blocks, in order. */
  members: (group: string) => Member[] | undefined;
  /** Whether a reply is folded whole into a group drawn earlier. */
  hidden: (message: string) => boolean;
}

/**
 * One reply's blocks inside a group's body. A reply folded whole keeps its anchor here; one drawn
 * itself has it there. `changed`: its changed instructions, drawn above its blocks.
 */
function GroupReply(props: {
  id: string;
  message: Message;
  blocks: number[];
  tools: ToolsView;
  conversation: string;
  resultOf: (call: string) => ToolResult | undefined;
  turn: TurnView;
  changed: PromptView | undefined;
}) {
  const blocks = () => (
    <For each={props.blocks}>
      {(i) => (
        <Show when={props.message.blocks[i]}>
          {(b) => <BlockView block={b()} last={false} conversation={props.conversation} resultOf={props.resultOf} turn={props.turn} />}
        </Show>
      )}
    </For>
  );
  return (
    <Show when={props.tools.hidden(props.id)} fallback={blocks()}>
      <div class={L.TOOL_GROUP_REPLY} id={props.id} tabindex="-1" data-message={props.id} data-role="assistant" data-folded>
        <Show when={props.changed}>{(v) => <div class={L.MSG_HEAD}><PromptSourcesButton message={props.id} view={v()} /></div>}</Show>
        {blocks()}
      </div>
    </Show>
  );
}

export function ToolGroup(props: {
  group: string;
  tools: ToolsView;
  messageOf: (id: string) => Message | undefined;
  conversation: string;
  resultOf: (call: string) => ToolResult | undefined;
  turn: TurnView;
  /** A reply's instructions, by message id (state/promptSources.ts); absent: none shown. */
  prompt?: (id: string) => PromptView | undefined;
}) {
  const [open, setOpen] = createSignal(false);
  const members = () => props.tools.members(props.group) ?? [];
  /** The replies its blocks are in, in order: strings, so the body is kept while the group grows. */
  const messages = createMemo(() => [...new Set(members().map((m) => m.message))], undefined, {
    equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]),
  });
  const blocksOf = (message: string) => members().filter((m) => m.message === message).map((m) => m.block);
  const declined = useDeclined();
  const summary = createMemo(() =>
    summarize(members().flatMap((m) => {
      const b = props.messageOf(m.message)?.blocks[m.block];
      return b?.type === "toolCall" ? [{ name: toolWords(b.name), state: stepState(props.resultOf(b.id), declined(b.id)) }] : [];
    })),
  );
  /** ✕ when every call failed, ⚠ when some did; the failed count takes the mark's colour, the declined one stays muted. */
  const state = () => groupState(summary());
  /** The last reply, when it is folded whole: the group ends it, so it carries its lines. */
  const ended = () => { const id = messages().at(-1); return id !== undefined && props.tools.hidden(id) ? id : null; };
  const tail = () => { const id = ended(); const d = id === null ? undefined : props.turn.done(id); return d?.place === "tail" ? d : false; };
  const waitHere = () => {
    const l = waitOf(props.turn.live());
    return l !== null && !l.head && l.at !== null && l.at === ended() ? l : false;
  };
  /** The changed instructions of the replies folded whole into it, which are not drawn themselves. */
  const changes = createMemo(() => foldedChanges(messages(), props.tools.hidden, props.prompt));
  /** Opened, a reply's own; closed, the first one stands for the group. */
  const changedIn = (id: string) => (open() ? changes().find((c) => c.message === id)?.view : undefined);
  return (
    <>
      <Show when={!open() && changes()[0]}>
        {(c) => <div class={L.MSG_HEAD} data-group-prompt={props.group}><PromptSourcesButton message={c().message} view={c().view} /></div>}
      </Show>
      <details class={L.TOOL_GROUP} data-tool-group={props.group} onToggle={(e) => setOpen(e.currentTarget.open)}>
        <summary class={L.TOOL_GROUP_SUMMARY} title={toolsText(summary())}>
          <span class={L.TOOL_GROUP_CHEVRON} aria-hidden="true">›</span>
          <span class={`${L.STEP_MARK[state()]} ${L.TOOL_GROUP_FIXED}`} aria-hidden="true" data-group-state={state()}>
            {STEP_GLYPH[state()]}
          </span>
          <span class="sr-only">{tt(STEP_WORDS[state()])}</span>
          <span class={L.TOOL_GROUP_FIXED} data-part="tool-group-count">{summary().total} tool calls</span>
          <span class={L.TOOL_GROUP_TOOLS} data-part="tool-group-tools">· {toolsText(summary())}</span>
          <Show when={summary().failed > 0}>
            <span class={`${L.STEP_MARK[state()]} ${L.TOOL_GROUP_FIXED}`} data-part="tool-group-failed">{tt("group.failed", { count: summary().failed })}</span>
          </Show>
          <Show when={summary().declined > 0}>
            <span class={`${L.STEP_MARK.declined} ${L.TOOL_GROUP_FIXED}`} data-part="tool-group-declined">{tt("group.declined", { count: summary().declined })}</span>
          </Show>
        </summary>
        <div class={L.TOOL_GROUP_BODY}>
          <For each={messages()}>
            {(id) => (
              <Show when={props.messageOf(id)}>
                {(m) => (
                  <GroupReply id={id} message={m()} blocks={blocksOf(id)} tools={props.tools} conversation={props.conversation} resultOf={props.resultOf} turn={props.turn} changed={changedIn(id)} />
                )}
              </Show>
            )}
          </For>
        </div>
      </details>
      <Show when={tail()}>{(d) => <DoneTail ms={d().ms} />}</Show>
      <Show when={waitHere()}>{(l) => <WaitLine turn={props.turn} wait={l()} />}</Show>
    </>
  );
}
