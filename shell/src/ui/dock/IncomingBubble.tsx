// A message another conversation's agent sent with `papote.send_message` (incomingMessage.ts), drawn
// in a warning-tinted bubble on the person's side: a header (bot icon, "Agent <name> · from «title»",
// the title a link that opens that conversation), then the body only, as Markdown (an agent wrote it). That the person did not write
// it is said on the icon's tooltip and to screen readers. The body keeps `data-message-text`, so the
// message menu's Copy text reads it.

import { followConversation } from "../../state/conversationFollow";
import { conversationAddress, type ConversationLink } from "../../state/conversationLink";
import { Icon } from "../lib/Icon";
import type { IncomingMessage } from "./incomingMessage";
import { MessageMarkdown } from "./MessageMarkdown";
import * as L from "./look";

const NOTE = "Sent by an agent; you did not write it";

/** The bubble of `message`; `id` is the message's anchor and `ref` receives the bubble (its right-click menu is declared there). */
export function IncomingBubble(props: { message: IncomingMessage; id: string; ref: (el: HTMLElement) => void }) {
  const to = (): ConversationLink => ({ id: props.message.conversationId, message: null });
  return (
    <div ref={props.ref} class={L.MSG_INCOMING} id={props.id} tabindex="-1" data-message={props.id} data-role="incoming">
      <p class={L.MSG_INCOMING_HEAD}>
        <span title={NOTE} class="inline-flex flex-none" data-incoming-note="">
          <Icon name="bot" class="inline-[1em] block-[1em]" />
          <span class="sr-only">{NOTE}. </span>
        </span>
        <span class="min-inline-0 truncate">
          Agent {props.message.agent} · from «
          <a
            class={L.MSG_INCOMING_LINK}
            href={conversationAddress(to())}
            data-incoming-source={props.message.conversationId}
            onClick={(e) => {
              if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
              e.preventDefault();
              followConversation(to());
            }}
          >{props.message.title}</a>
          »
        </span>
      </p>
      <MessageMarkdown text={props.message.body} />
    </div>
  );
}
