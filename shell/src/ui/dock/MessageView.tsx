// One message. A user message draws its images first (MessageImages), then its files (MessageFiles), then its text. Each text block reads its own store path, so an `append` redraws that text node
// and nothing else. A settled reply text is drawn as Markdown (MessageMarkdown.tsx), the links of
// plugin schemes as chips, all the message's links asked in one go; the block text streams into
// is Markdown too, parsed again at a bounded rate. A user's text stays plain, its links as chips.
// Tool results (role `tool`) are not drawn: their card or step says it. Blocks are drawn by
// Blocks.tsx; tool calls in a row are folded into a ToolGroup where the first of them stands.
// A reply has no face beside it: the first reply of a turn carries the agent's name line, and the
// live turn's mark moves between that line, a running tool's row and a wait line (TurnLines.tsx).
// The instructions a reply's model call was given sit beside that name line; a later reply of the
// turn shows them only when they changed (PromptSourcesButton.tsx); a reply folded whole into a
// tool group has its change shown by the group (ToolGroup.tsx).
// A right-click on a message offers Copy text, Copy as Markdown | Copy link to message (dockMenus.ts),
// then what plugins and prepared conversations lend the place `conversation/message` (messageLends.ts).

import type { Message } from "@bindings/Message";
import { For, Match, Show, Switch, createMemo } from "solid-js";
import type { ToolResult } from "../../state/command";
import { linksOf } from "../../state/linkText";
import { LinkedText, useLinkResolution } from "../links/LinkedText";
import { BlockView } from "./Blocks";
import { IncomingBubble } from "./IncomingBubble";
import { incomingIn, markedOf, noticeIn, secretNoticeIn } from "./markedMessage";
import { NoticeBubble } from "./NoticeBubble";
import { SecretNotice } from "./SecretNotice";
import { MessageFiles } from "./MessageFiles";
import { MessageImages } from "./MessageImages";
import { ToolGroup, type ToolsView } from "./ToolGroup";
import { TurnHead, WaitLine, type TurnView } from "./TurnLines";
import { waitOf } from "../../state/turn";
import * as L from "./look";
import { contextMenu, type MenuEntry } from "../lib/contextMenu";
import { shownText } from "../lib/shownText";
import { conversationCopy } from "./conversationCopy";
import { conversationLink, messageEntries } from "./dockMenus";
import { tt } from "../../state/turnStrings";
import type { PromptView } from "../../state/promptSources";
import { PromptSourcesButton } from "./PromptSourcesButton";

/**
 * Declares `el`'s menu: its text as shown (the `data-message-text` paragraphs) and as written, then
 * what the plugins and presets of its conversation's workspace lend a message (messageLends.ts).
 */
function messageMenu(el: HTMLElement, message: () => Message, lends: () => MessageLends | undefined): void {
  contextMenu(el, () => {
    const m = message();
    const markdown = m.blocks.flatMap((b) => (b.type === "text" ? [b.text] : [])).join("\n\n");
    // Without the controls drawn among the text (a code block's copy button and its "Copied").
    const text = Array.from(el.querySelectorAll<HTMLElement>("[data-message-text]"), shownText).join("\n\n");
    const link = conversationLink(location.origin, m.conversationId, m.id);
    // Its link is said copied in a toast; its text is not (the title is no part of either).
    return [...messageEntries({ text, markdown, link }, conversationCopy(() => "")), ...(lends()?.(m) ?? [])];
  });
}

/** What a message's menu adds after its copy items (messageLends.ts's `useMessageLends`). */
export type MessageLends = (message: Message) => MenuEntry[];

/**
 * `resultOf`: the result of a tool call of the conversation, by the call's id; `turn`: where its turn stands.
 * `tools`: which blocks are folded into tool groups (ToolGroup.tsx); `messageOf`: a message of the
 * conversation by id, for a group's blocks in later replies.
 */
export function MessageView(props: {
  message: Message;
  resultOf: (call: string) => ToolResult | undefined;
  turn: TurnView;
  tools?: ToolsView;
  messageOf?: (id: string) => Message | undefined;
  /** A nested run's message: the agent that called it, whose task its first message is. */
  task?: string;
  /** A reply's instructions, by message id (state/promptSources.ts); absent: none shown. */
  prompt?: (id: string) => PromptView | undefined;
  /** What its menu adds after the copy items; absent: the copy items alone. */
  lends?: MessageLends;
}) {
  const streaming = () => props.message.status === "streaming";
  /** The live turn's wait line at this reply's end (its name line holds it when it opens the turn). */
  const waitHere = () => {
    const l = waitOf(props.turn.live());
    return l !== null && !l.head && l.at === props.message.id ? l : false;
  };
  /** The live turn's wait is drawn here, by the name line or a wait line. */
  const waitsHere = () => waitOf(props.turn.live())?.at === props.message.id;
  const links = createMemo(() => {
    if (streaming()) return [];
    const texts: string[] = [];
    for (const b of props.message.blocks) if (b.type === "text") texts.push(b.text);
    return linksOf(texts);
  });
  useLinkResolution(links);
  /** The message read as one another conversation's agent sent, or a notice Papote wrote (not a nested run's task). */
  const marked = createMemo(() => (props.task === undefined ? markedOf(props.message) : null));
  const incoming = () => incomingIn(marked());
  const notice = () => noticeIn(marked());
  const secretNotice = () => secretNoticeIn(marked());
  /** The instructions its model call was given (on the turn's name line), drawn alone on a later reply when they changed. */
  const prompt = () => props.prompt?.(props.message.id);
  const changedPrompt = () => { const v = prompt(); return v?.changes ? v : undefined; };
  return (
    <Switch>
      <Match when={incoming()}>
        {(m) => <IncomingBubble message={m()} id={props.message.id} ref={(el) => { messageMenu(el, () => props.message, () => props.lends); }} />}
      </Match>
      <Match when={notice()}>
        {(n) => <NoticeBubble notice={n()} id={props.message.id} ref={(el) => { messageMenu(el, () => props.message, () => props.lends); }} />}
      </Match>
      <Match when={secretNotice()}>
        {(body) => <SecretNotice body={body()} id={props.message.id} ref={(el) => { messageMenu(el, () => props.message, () => props.lends); }} />}
      </Match>
      <Match when={props.message.role === "user"}>
        <div
          ref={(el) => { messageMenu(el, () => props.message, () => props.lends); }}
          class={props.task !== undefined ? L.NESTED_TASK : L.MSG_USER}
          id={props.message.id}
          tabindex="-1"
          data-message={props.message.id}
          data-role={props.task !== undefined ? "task" : "user"}
        >
          <Show when={props.task}>{(caller) => <p class={L.TURN_WHO}>{tt("nested.task", { caller: caller() })}</p>}</Show>
          <Show when={props.message.blocks.some((b) => b.type === "image")}>
            <MessageImages conversation={props.message.conversationId} blocks={props.message.blocks} />
          </Show>
          <Show when={props.message.blocks.some((b) => b.type === "file")}>
            <MessageFiles blocks={props.message.blocks} />
          </Show>
          <For each={props.message.blocks}>
            {(block) => <Show when={block.type === "text" && block.text !== "" && block}>{(b) => <p class={L.MSG_TEXT} data-message-text=""><LinkedText text={b().text} resolve={false} /></p>}</Show>}
          </For>
        </div>
      </Match>
      <Match when={props.message.role === "assistant"}>
        <div
          ref={(el) => { messageMenu(el, () => props.message, () => props.lends); }}
          class={L.MSG_AGENT}
          id={props.message.id}
          tabindex="-1"
          data-message={props.message.id}
          data-role="assistant"
          data-status={props.message.status}
          aria-busy={streaming()}
        >
          <div class={L.MSG_BODY}>
            <Show
              when={props.turn.isHead(props.message.id)}
              fallback={
                <>
                  <span class="sr-only">{props.turn.author(props.message.id)}:</span>
                  <Show when={changedPrompt()}>
                    {(v) => <div class={L.MSG_HEAD}><PromptSourcesButton message={props.message.id} view={v()} /></div>}
                  </Show>
                </>
              }
            >
              <div class={L.MSG_HEAD}>
                <TurnHead message={props.message.id} turn={props.turn} />
                <Show when={prompt()}>{(v) => <PromptSourcesButton message={props.message.id} view={v()} />}</Show>
              </div>
            </Show>
            <Show
              when={props.tools?.parts(props.message.id)}
              fallback={
                <For each={props.message.blocks}>
                  {(block, i) => (
                    <BlockView
                      block={block}
                      last={streaming() && i() === props.message.blocks.length - 1}
                      conversation={props.message.conversationId}
                      resultOf={props.resultOf}
                      turn={props.turn}
                      keep={`msg:${props.message.id}.${String(i())}`}
                    />
                  )}
                </For>
              }
            >
              {(parts) => (
                // Some blocks are folded into a tool group: its own blocks, and the group where its first call stands.
                <For each={parts()}>
                  {(part) => (
                    <Show
                      when={part.startsWith("g:") && props.tools && props.messageOf ? { tools: props.tools, messageOf: props.messageOf } : false}
                      fallback={
                        <Show when={props.message.blocks[Number(part.slice(2))]}>
                          {(block) => (
                            <BlockView block={block()} last={false} conversation={props.message.conversationId} resultOf={props.resultOf} turn={props.turn} keep={`msg:${props.message.id}.${part.slice(2)}`} />
                          )}
                        </Show>
                      }
                    >
                      {(g) => (
                        <ToolGroup
                          group={part}
                          tools={g().tools}
                          messageOf={g().messageOf}
                          conversation={props.message.conversationId}
                          resultOf={props.resultOf}
                          turn={props.turn}
                          prompt={props.prompt}
                        />
                      )}
                    </Show>
                  )}
                </For>
              )}
            </Show>
            <Show when={waitHere()}>{(l) => <WaitLine turn={props.turn} wait={l()} />}</Show>
            <Show when={streaming() && props.message.blocks.length === 0 && !waitsHere()}>
              <p class={L.MSG_THINKING_TEXT}>Thinking…<span class={L.CARET} aria-hidden="true" /></p>
            </Show>
            <Show when={streaming() && props.message.blocks.at(-1)?.type !== "text" && props.message.blocks.length > 0}>
              <span class={L.CARET} aria-hidden="true" />
            </Show>
            <Show when={props.message.status === "interrupted"}>
              <span class={L.CUT}>Cut off before this answer was finished; the card below says why.</span>
            </Show>
            <Show when={props.message.status === "stopped"}>
              <span class={L.CUT_STOPPED} data-stopped><span aria-hidden="true">■</span> Stopped</span>
            </Show>
          </div>
        </div>
      </Match>
    </Switch>
  );
}
