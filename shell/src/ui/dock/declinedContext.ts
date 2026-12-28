// Which tool calls of the open conversation raised a card the person declined (state/toolSteps.ts
// declinedCalls), for the steps and tool groups drawn deep under it: ConversationView provides it,
// so each call reads it without a prop threaded through every message and group. Outside a
// conversation (a test, a preview) no call is declined.

import { createContext, useContext } from "solid-js";

export const DeclinedContext = createContext<(call: string) => boolean>(() => false);

/** Whether the person declined the card the call `call` raised. */
export function useDeclined(): (call: string) => boolean {
  return useContext(DeclinedContext);
}
