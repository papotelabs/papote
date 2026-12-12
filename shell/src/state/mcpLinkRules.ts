// The rules Settings › MCP servers draws from (wiki: External MCP servers › The settings page,
// Statuses): a status's tone, the host line, the cost estimate, the draft sent from the form, a
// refusal's reason and the field a `-32602` names. Pure: the calls are mcpLinks.ts.

import type { LinkAuth } from "@bindings/LinkAuth";
import type { LinkDraft } from "@bindings/LinkDraft";
import type { LinkField } from "@bindings/LinkField";
import type { LinkStatus } from "@bindings/LinkStatus";
import type { LinkTool } from "@bindings/LinkTool";
import type { LocalKind } from "@bindings/LocalKind";
import type { McpLinkView } from "@bindings/McpLinkView";
import type { McpRefusalData } from "@bindings/McpRefusalData";
import { isRecord } from "../api/json";
import { RpcFailure, codes } from "../api/rpc";

/* ---------- What the page draws ---------- */

/** A status's look: `ok` connected, `wait` needs sign-in, `bad` failing, `off` unchecked. */
export type StatusTone = "ok" | "wait" | "bad" | "off";

export function statusTone(status: LinkStatus): StatusTone {
  switch (status.state) {
    case "connected": return "ok";
    case "needsSignIn": return "wait";
    case "failing": return "bad";
    case "unchecked": return "off";
  }
}

/** Why it needs sign-in or fails, in the server's words; null when connected or unchecked. */
export function statusReason(status: LinkStatus): string | null {
  return status.state === "needsSignIn" || status.state === "failing" ? status.reason : null;
}

/** Whether the row asks something of the person: a sign-in or a failure. */
export function needsYou(link: McpLinkView): boolean {
  return link.status.state === "needsSignIn" || link.status.state === "failing";
}

/** The address's host (with its port), or the address itself when it does not read as a URL. */
export function hostOf(url: string): string {
  try {
    return new URL(url).host || url;
  } catch {
    return url;
  }
}

const LOOPBACK = /^(localhost|127(?:\.\d{1,3}){3}|\[?::1\]?)$/i;

/** Where a confirmed local address is: this computer (loopback) or the network. */
export function localKindOf(address: string): LocalKind {
  return LOOPBACK.test(address.replace(/:\d+$/, "")) ? "loopback" : "private";
}

/** Each link's first letter, for its mark: the server gives no logo. */
export function markOf(name: string): string {
  const first = new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(name.trim())[Symbol.iterator]().next();
  return first.done === true ? "?" : first.value.segment.toLocaleUpperCase();
}

/** One of eight hues for a link's mark, the same for an id every time. */
export function hueOf(id: string): number {
  let h = 0;
  for (let i = 0; i < id.length; i++) h = (h * 31 + (id.codePointAt(i) ?? 0)) % 8;
  return h;
}

/** The text a tool adds to a turn: its name, description and input schema. */
function toolText(tool: LinkTool): number {
  return tool.name.length + tool.description.length + JSON.stringify(tool.inputSchema ?? null).length;
}

/**
 * An estimate of the tokens the tools that are on add to each turn: characters ÷ 4, as the
 * compaction estimate counts (wiki: "Cost line"), rounded to the nearest hundred above 1,000.
 */
export function costTokens(tools: readonly LinkTool[]): number {
  const chars = tools.filter((t) => t.on && t.approved).reduce((n, t) => n + toolText(t), 0);
  const tokens = Math.ceil(chars / 4);
  return tokens >= 1000 ? Math.round(tokens / 100) * 100 : tokens;
}

/** The tools whose description or schema the person has not approved (new or changed). */
export function unapproved(tools: readonly LinkTool[]): LinkTool[] {
  return tools.filter((t) => !t.approved);
}

/** A first line of the description, for the row; the whole one is in Review. */
export function firstLine(text: string): string {
  return text.split(/\r?\n/, 1)[0]?.trim() ?? "";
}

/* ---------- The draft ---------- */

/** The add or edit form's fields. The secret is not one: it stays in its field. */
export interface DraftFields {
  id: string;
  name: string;
  url: string;
  auth: LinkAuth;
  headerName: string;
  /** The local address the person ticked, or null. */
  localAddress: string | null;
  /** Seconds as typed; blank for the default. */
  timeout: string;
  /** The OAuth client id as typed (Advanced); blank to let the sign-in register Papote. */
  clientId: string;
}

export const EMPTY_FIELDS: DraftFields = { id: "", name: "", url: "", auth: "none", headerName: "", localAddress: null, timeout: "", clientId: "" };

/** A saved link's fields, to edit. */
export function fieldsOf(link: McpLinkView): DraftFields {
  return {
    id: link.id,
    name: link.name,
    url: link.url,
    auth: link.auth,
    headerName: link.headerName ?? "",
    localAddress: link.localAddress,
    timeout: String(link.callTimeoutSeconds),
    clientId: link.clientId ?? "",
  };
}

/** Whether this kind of authentication takes a secret the person types (OAuth gets its own). */
export function takesSecret(auth: LinkAuth): boolean {
  return auth === "bearer" || auth === "header";
}

/** The draft to send: blank optional fields left out, the secret only when one was typed. */
export function draftOf(fields: DraftFields, secret: string): LinkDraft {
  const draft: LinkDraft = { id: fields.id.trim(), name: fields.name.trim(), url: fields.url.trim(), auth: fields.auth };
  if (fields.auth === "header" && fields.headerName.trim() !== "") draft.headerName = fields.headerName.trim();
  if (fields.auth === "oauth" && fields.clientId.trim() !== "") draft.clientId = fields.clientId.trim();
  if (fields.localAddress !== null) draft.localAddress = fields.localAddress;
  const seconds = Number.parseInt(fields.timeout.trim(), 10);
  if (fields.timeout.trim() !== "" && Number.isFinite(seconds)) draft.callTimeoutSeconds = seconds;
  if (takesSecret(fields.auth) && secret !== "") draft.secret = secret;
  return draft;
}

/** An id from a name: lower case, `-` for the rest, a letter first, 24 characters at most. */
export function suggestId(name: string): string {
  const slug = name
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^[^a-z]+/, "")
    .slice(0, 24);
  let end = slug.length;
  while (end > 0 && slug[end - 1] === "-") end--;
  return slug.slice(0, end);
}

/**
 * Whether the edit needs the secret typed again: a new origin or a new kind of authentication
 * that takes one (the server refuses `mcp.update` without it).
 */
export function editNeedsSecret(saved: McpLinkView, fields: DraftFields): boolean {
  if (!takesSecret(fields.auth)) return false;
  if (fields.auth !== saved.auth) return true;
  return originOf(fields.url) !== originOf(saved.url);
}

function originOf(url: string): string {
  try {
    return new URL(url.trim()).origin;
  } catch {
    return url.trim();
  }
}

/* ---------- Errors ---------- */

/** A field of the form a refusal can name. */
export type DraftField = "id" | "name" | "url" | "headerName" | "clientId" | "secret" | "timeout";

/** The link fields a `-32602` names in its `data` (`InvalidFieldData`). */
const LINK_FIELDS: readonly LinkField[] = ["id", "name", "url", "headerName", "clientId", "secret", "localAddress", "callTimeoutSeconds", "tools"];

/** The field the server names in `error.data.field`; null when `data` is absent or unknown. */
function namedField(error: RpcFailure): LinkField | null {
  if (!isRecord(error.data)) return null;
  const f = error.data.field;
  return LINK_FIELDS.find((k) => k === f) ?? null;
}

/** The field of a message in words, for a server that did not name it. */
function fieldInWords(message: string): LinkField | null {
  const m = message.toLowerCase();
  if (/client id/.test(m)) return "clientId";
  if (/\bid\b/.test(m)) return "id";
  if (/header name|header needs its name|header papote sets|a header name/.test(m)) return "headerName";
  if (/\bname must\b|\bthe name\b/.test(m)) return "name";
  if (/token|secret|credential|header value/.test(m)) return "secret";
  if (/timeout|seconds/.test(m)) return "callTimeoutSeconds";
  if (/address|http|url|host/.test(m)) return "url";
  return null;
}

/**
 * The field a `-32602` is about: `error.data.field` first, the words of the message only when
 * `data` is absent (`invalid id: …`, `the address …`). Null when none: the message is then shown
 * above the buttons.
 */
export function invalidFieldOf(error: unknown): LinkField | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.invalidParams) return null;
  if (error.data !== undefined && error.data !== null) return namedField(error);
  return fieldInWords(error.message);
}

/** `invalidFieldOf`, for the Settings form: a field it has; null for the rest (shown above the buttons). */
export function fieldOfInvalid(error: unknown): DraftField | null {
  const f = invalidFieldOf(error);
  if (f === "callTimeoutSeconds") return "timeout";
  return f === "id" || f === "name" || f === "url" || f === "headerName" || f === "clientId" || f === "secret" ? f : null;
}

/** `data` of a `-32002` from `mcp.*`, read; null for anything else (a locked store is the secrets'). */
export function mcpRefusalOf(error: unknown): McpRefusalData | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.conflict || !isRecord(error.data)) return null;
  const d = error.data;
  switch (d.reason) {
    case "failed": return { reason: "failed" };
    case "needs-sign-in": return { reason: "needs-sign-in" };
    case "plugin-clash": return { reason: "plugin-clash" };
    case "needs-confirmation": {
      const local = isRecord(d.local) ? d.local : null;
      const address = typeof local?.address === "string" ? local.address : null;
      const kind = local?.kind === "loopback" || local?.kind === "private" ? local.kind : null;
      return address !== null && kind !== null ? { reason: "needs-confirmation", local: { address, kind } } : null;
    }
    default: return null;
  }
}
