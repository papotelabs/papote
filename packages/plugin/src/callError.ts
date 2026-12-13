// A refused or failed call, as every view's promise rejects with it: a worker view's `call`,
// `openExternal`, `proposeConversation`… (`@papote/plugin/view`) and a page view's
// `ctx.proposeConversation` (`@papote/plugin/page`). One class, so `e.code` reads alike in both.

/**
 * A failed `call`: the handler's own error when it threw one. `data` is that error's own `data`
 * when it is an object of at most 4 KiB of JSON (`{ reason: "needs-approval" }`), so a view can
 * act on why; absent when the handler gave none or gave something else.
 */
export class CallError extends Error {
  override name = "CallError";
  constructor(
    readonly code: number | string,
    message: string,
    readonly data?: Readonly<Record<string, unknown>>,
  ) {
    super(message);
  }
}
