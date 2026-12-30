// A queued message's bubble (QueuedMessages.tsx), faded and dashed until the agent reads it: the
// person's own, its images, files and text as written; or, for one another conversation's agent
// sent or a notice Papote wrote (markedMessage.ts), that bubble's header and body in its own tone,
// never the marker text.

import type { Message } from "@bindings/Message";
import { For, Match, Show, Switch, createMemo } from "solid-js";
import { IncomingContent } from "./IncomingBubble";
import { incomingIn, markedOf, noticeIn } from "./markedMessage";
import { MessageFiles } from "./MessageFiles";
import { MessageImages } from "./MessageImages";
import { NoticeContent } from "./NoticeBubble";
import * as L from "./look";

/** The bubble of queued message `message`. */
export function QueuedBubble(props: { message: Message }) {
  const marked = createMemo(() => markedOf(props.message));
  const m = () => props.message;
  return (
    <Switch
      fallback={
        <div class={L.QUEUED_BUBBLE} id={m().id} data-message={m().id} data-role="user" data-status="queued">
          <Show when={m().blocks.some((b) => b.type === "image")}>
            <MessageImages conversation={m().conversationId} blocks={m().blocks} />
          </Show>
          <Show when={m().blocks.some((b) => b.type === "file")}>
            <MessageFiles blocks={m().blocks} />
          </Show>
          <For each={m().blocks}>
            {(block) => (
              <Show when={block.type === "text" && block.text !== "" && block}>
                {(b) => <p class={L.MSG_TEXT} data-message-text="">{b().text}</p>}
              </Show>
            )}
          </For>
        </div>
      }
    >
      <Match when={noticeIn(marked())}>
        {(n) => (
          <div class={L.QUEUED_NOTICE} id={m().id} data-message={m().id} data-role="notice" data-status="queued">
            <NoticeContent notice={n()} />
          </div>
        )}
      </Match>
      <Match when={incomingIn(marked())}>
        {(k) => (
          <div class={L.QUEUED_INCOMING} id={m().id} data-message={m().id} data-role="incoming" data-status="queued">
            <IncomingContent message={k()} />
          </div>
        )}
      </Match>
    </Switch>
  );
}
