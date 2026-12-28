// What the add and edit forms of Settings › MCP servers check themselves before anything is sent
// (on Test, Add and Save, and on leaving a field that was edited): the name, the ID and the
// address, by the server's own rules (crates/papote-core/src/link: `LinkId::parse` in id.rs,
// `check_name` and `check_url` in check.rs), so a typing mistake is said in plain words at its
// field, at once. The server stays the judge: what it refuses still shows at its field
// (mcpLinkRules.ts, `fieldOfInvalid`), and an address on this computer or the network is left to
// its confirmation. Pure: the words are the caller's (mcpStrings.ts, `invalid.<problem>`).

import { ipv6Of } from "./localLinks";
import type { DraftFields } from "./mcpLinkRules";

/** The fields checked here, in the form's order: the first with a problem takes the focus. */
export const CHECKED_FIELDS = ["name", "id", "url"] as const;
export type CheckedField = (typeof CHECKED_FIELDS)[number];

/** What is wrong with a field, by the key of its sentence. */
export type DraftProblem =
  | "name.empty" | "name.long" | "name.plain"
  | "id.empty" | "id.shape" | "id.reserved" | "id.taken"
  | "url.empty" | "url.long" | "url.notAddress" | "url.credentials" | "url.query" | "url.scheme" | "url.httpLocal";

export type DraftProblems = Partial<Record<CheckedField, DraftProblem>>;

/** `MAX_LINK_NAME` and `MAX_LINK_URL` of check.rs, in characters. */
const MAX_NAME = 60;
const MAX_URL = 2000;
/** `[a-z][a-z0-9-]{0,23}`: `LinkId::parse`. */
const ID_SHAPE = /^[a-z][a-z0-9-]{0,23}$/;
/** `RESERVED_IDS` of plugin/names.rs, and `add`, the add form's own address. */
const RESERVED_IDS: readonly string[] = ["papote", "shell", "conversation", "own", "mcp", "account", "workspaces", "add"];
/** A control character, or one that changes the direction text is drawn in (`is_bidi_control`). */
const NOT_PLAIN = /[\p{Cc}\u061C\u200E\u200F\u202A-\u202E\u2066-\u2069]/u;
/** This computer, as the URL parser writes a name or an IPv4 host: `localhost`, `127.x`. */
const LOOPBACK_HOST = /^(localhost|127(?:\.\d{1,3}){3})$/i;

/**
 * Whether an IPv6 host's eight groups are this computer as the server reads them (`canonical` of
 * plugin/network.rs, then `is_loopback`): `::1`, or a `127.x` carried in IPv6, whether mapped
 * (`::ffff:7f00:1`), IPv4-compatible (`::7f00:1`), behind NAT64 (`64:ff9b::7f00:1`), wrapped by
 * 6to4 (`2002:7f00:1::`) or a Teredo client's (`2001:0::/32`, its last 32 bits inverted).
 */
function loopbackIpv6(groups: readonly number[]): boolean {
  const [a = 0, b = 0, , , , f = 0, high = 0, low = 0] = groups;
  const zeros = groups.slice(0, 5).every((g) => g === 0);
  // `::` and `::1` are IPv6's own unspecified and loopback addresses, not an IPv4 one carried.
  if (zeros && f === 0 && high === 0 && low <= 1) return low === 1;
  const nat64 = a === 0x64 && b === 0xff9b && groups.slice(2, 6).every((g) => g === 0);
  if ((zeros && (f === 0 || f === 0xffff)) || nat64) return high >> 8 === 127;
  if (a === 0x2002) return b >> 8 === 127;
  return a === 0x2001 && b === 0 && high >> 8 === 0x80;
}

/** Whether `hostname`, as the URL parser writes it (an IPv6 one in brackets), is this computer. */
function loopbackHost(hostname: string): boolean {
  if (!hostname.startsWith("[")) return LOOPBACK_HOST.test(hostname);
  const groups = ipv6Of(hostname.slice(1, -1));
  return groups !== null && loopbackIpv6(groups);
}

export function isChecked(field: string): field is CheckedField {
  return CHECKED_FIELDS.some((f) => f === field);
}

function nameProblem(name: string): DraftProblem | null {
  const text = name.trim();
  if (text === "") return "name.empty";
  if (Array.from(text).length > MAX_NAME) return "name.long";
  return NOT_PLAIN.test(text) ? "name.plain" : null;
}

function idProblem(id: string, taken: readonly string[]): DraftProblem | null {
  const text = id.trim();
  if (text === "") return "id.empty";
  if (!ID_SHAPE.test(text)) return "id.shape";
  if (RESERVED_IDS.includes(text)) return "id.reserved";
  return taken.includes(text) ? "id.taken" : null;
}

/**
 * `check_url`'s order: its length, that it reads as an address, no user or password, no query or
 * fragment, a host, then `https://`, or `http://` to this computer alone (which the server then
 * asks to confirm, as it does an `https://` address on the network).
 */
function urlProblem(address: string): DraftProblem | null {
  const text = address.trim();
  if (text === "") return "url.empty";
  if (Array.from(text).length > MAX_URL) return "url.long";
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return "url.notAddress";
  }
  if (url.username !== "" || url.password !== "") return "url.credentials";
  // As typed: the parser reads a bare `?` or `#` as no query and no fragment, the server does not.
  if (/[?#]/.test(text)) return "url.query";
  if (url.hostname === "") return "url.notAddress";
  if (url.protocol === "https:") return null;
  if (url.protocol !== "http:") return "url.scheme";
  return loopbackHost(url.hostname) ? null : "url.httpLocal";
}

/**
 * What is wrong with `field` as typed; null when the server's rules would take it. `taken`: the
 * ids of the saved links, or null when the id is fixed (Edit) and so not checked.
 */
export function fieldProblem(field: CheckedField, fields: DraftFields, taken: readonly string[] | null): DraftProblem | null {
  switch (field) {
    case "name": return nameProblem(fields.name);
    case "id": return taken === null ? null : idProblem(fields.id, taken);
    case "url": return urlProblem(fields.url);
  }
}

/** Every checked field's problem at once, in the form's order. */
export function draftProblems(fields: DraftFields, taken: readonly string[] | null): DraftProblems {
  const found: DraftProblems = {};
  for (const field of CHECKED_FIELDS) {
    const problem = fieldProblem(field, fields, taken);
    if (problem !== null) found[field] = problem;
  }
  return found;
}

/** The first field with a problem, which takes the focus; null when there is none. */
export function firstProblem(found: DraftProblems): CheckedField | null {
  return CHECKED_FIELDS.find((f) => found[f] !== undefined) ?? null;
}
