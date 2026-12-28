// A first message that failed to go: the conversation exists, its text waits in the composer, and a
// toast says why (the error's own reason), so the person is not left with an unexplained empty chat.

import { toasts } from "./toasts";
import { withoutTrailingDots } from "./trailingDots";

const owner = {};

/** Says in a toast that conversation `id`'s first message was not sent, and why (`reason`). */
export function reportFirstMessageFailure(id: string, reason: string): void {
  const text = `The conversation was started, but its first message was not sent: ${withoutTrailingDots(reason.trim())}. Your text is in its box; send it again.`;
  toasts.pushView(owner, `start:${id}`, "Papote", { text, tone: "danger", cause: reason }, null);
}
