// The notice a secret conversation starts with (state/secretConversation.ts; the core saves it as a
// message of Papote's, papoteNotice.ts `parseSecretNotice`): drawn as a warning, with the lock, not
// as the person's own words. The body keeps `data-message-text`, so the message menu's Copy text
// reads it. Written by Papote, which the lock's tooltip and screen readers say.

import { Icon } from "../lib/Icon";
import { scv } from "../../state/secretConvStrings";
import { MessageMarkdown } from "./MessageMarkdown";
import * as L from "./look";

/** The bubble of the start notice with `body`; `id` is the message's anchor and `ref` receives it (its right-click menu is declared there). */
export function SecretNotice(props: { body: string; id: string; ref: (el: HTMLElement) => void }) {
  return (
    <div ref={props.ref} class={L.MSG_SECRET} id={props.id} tabindex="-1" data-message={props.id} data-role="notice" data-notice-event="secret">
      <p class={L.MSG_SECRET_HEAD}>
        <span title={scv("notice.note")} class="inline-flex flex-none" data-part="secret-lock">
          <Icon name="lock" />
          <span class="sr-only">{scv("notice.note")}. </span>
        </span>
        <span class="min-inline-0">{scv("notice.title")}</span>
      </p>
      <MessageMarkdown text={props.body} />
    </div>
  );
}
