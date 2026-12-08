// The small pieces Settings › MCP servers and the `link-mcp` card share: a link's mark, its status
// chip (a symbol as well as a colour, wiki: Statuses), the authentication in words, the server's
// own hints about a tool, and a failure of an `mcp.*` call in words.

import type { LinkAuth } from "@bindings/LinkAuth";
import type { LinkStatus } from "@bindings/LinkStatus";
import type { ToolHints } from "@bindings/ToolHints";
import { For } from "solid-js";
import { readNotFound } from "../../../api/errorData";
import { RpcFailure, codes } from "../../../api/rpc";
import { hueOf, markOf, mcpRefusalOf, statusTone } from "../../../state/mcpLinkRules";
import { secretsRefusalOf } from "../../../state/secretRules";
import { askUnlock } from "../../../state/unlockPrompt";
import { mcx } from "./mcpStrings";
import { MARK, MARK_HUE, MARK_LG, STATUS, TAG } from "./look";

export function LinkMark(props: { id: string; name: string; large?: boolean }) {
  return (
    <span class={`${props.large ? MARK_LG : MARK} ${MARK_HUE[hueOf(props.id)]}`} aria-hidden="true">{markOf(props.name)}</span>
  );
}

const STATUS_WORD = {
  connected: "status.connected",
  needsSignIn: "status.needsSignIn",
  failing: "status.failing",
  unchecked: "status.unchecked",
} as const;

/** The status as a dot and a word; `clash` when a plugin of its id is added in the workspace shown. */
export function StatusChip(props: { status: LinkStatus; clash?: boolean }) {
  const tone = () => (props.clash ? "bad" : statusTone(props.status));
  return (
    <span class={STATUS[tone()]} data-link-status={props.clash ? "clash" : props.status.state}>
      {props.clash ? mcx("status.clash") : mcx(STATUS_WORD[props.status.state])}
    </span>
  );
}

/** How it signs in, in a word or two. */
export function authWords(auth: LinkAuth, headerName: string | null): string {
  switch (auth) {
    case "none": return mcx("auth.none");
    case "bearer": return mcx("auth.bearer");
    case "header": return mcx("auth.header", { name: headerName ?? "" });
    case "oauth": return mcx("auth.oauth");
  }
}

/** What the server says of a tool, in words: shown, never used by Papote. */
export function hintWords(hints: ToolHints): string[] {
  const words: string[] = [];
  if (hints.readOnly === true) words.push(mcx("hint.readOnly"));
  if (hints.readOnly === false) words.push(mcx("hint.notReadOnly"));
  if (hints.destructive === true) words.push(mcx("hint.destructive"));
  if (hints.idempotent === true) words.push(mcx("hint.idempotent"));
  if (hints.openWorld === true) words.push(mcx("hint.openWorld"));
  return words;
}

export function HintChips(props: { hints: ToolHints }) {
  return (
    <For each={hintWords(props.hints)}>
      {(w) => <span class={TAG} data-tool-hint="">{mcx("tool.says", { hint: w })}</span>}
    </For>
  );
}

/** A failed `mcp.*` call in words: the refusal's own, else the server's message through `messageOf`. */
export function mcpErrorText(error: unknown, workspace: string, messageOf: (error: unknown) => string): string {
  const refusal = mcpRefusalOf(error);
  switch (refusal?.reason) {
    case "failed": return mcx("refusal.failed", { message: messageOf(error) });
    case "needs-sign-in": return mcx("refusal.needsSignIn");
    case "plugin-clash": return mcx("refusal.clash", { workspace });
    default: break;
  }
  if (error instanceof RpcFailure && error.code === codes.notFound && readNotFound(error.data) === "unknown-mcp-link") return mcx("refusal.notFound");
  return messageOf(error);
}

/** A locked secret store opens the unlock prompt; answers whether the error was that. */
export function lockedOpensPrompt(error: unknown, workspace: string): boolean {
  if (secretsRefusalOf(error) !== "locked") return false;
  askUnlock({ workspace });
  return true;
}
