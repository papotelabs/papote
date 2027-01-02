// Settings › MCP servers' forms half typed, kept as drafts on this machine (formDrafts.ts): the
// Add page's fields, and a link's Edit form, tied to the link it edits. Never kept: the token or
// header value (the secret, which stays in its field), the local address confirmed (a consent),
// a Test's outcome (it is run again) and the workspaces ticked after it.

import type { LinkAuth } from "@bindings/LinkAuth";
import type { DraftFields } from "../../../state/mcpLinkRules";
import { formDraft, type FormDraft } from "../formDrafts";

const AUTHS: readonly LinkAuth[] = ["none", "bearer", "header", "oauth"];
const TEXT_FIELDS = ["id", "name", "url", "headerName", "timeout", "clientId"] as const;
type KeptField = (typeof TEXT_FIELDS)[number] | "auth";

/** The Add page's fields, and whether the id still follows the name. */
export const mcpAddDraft = formDraft(() => ({ workspace: null, form: "mcp/add" }), {
  id: "", name: "", url: "", auth: "none", headerName: "", timeout: "", clientId: "", idTyped: "",
});
/** A link's Edit form: which link, and its fields as typed. */
export const mcpEditDraft = formDraft(() => ({ workspace: null, form: "mcp/edit" }), {
  link: "", id: "", name: "", url: "", auth: "none", headerName: "", timeout: "", clientId: "",
});

/**
 * `base` with the kept fields over it; a kind of authentication not offered is `base`'s. No local
 * address. An address not kept (it carried a credential, keepableAddress) is `base`'s.
 */
export function keptFields(draft: FormDraft<KeptField>, base: DraftFields, held: boolean): DraftFields {
  if (!held) return { ...base };
  const auth = AUTHS.find((a) => a === draft.get("auth")) ?? base.auth;
  const out: DraftFields = { ...base, auth, localAddress: null };
  for (const f of TEXT_FIELDS) out[f] = draft.get(f);
  if (out.url === "") out.url = base.url;
  return out;
}

/** Writes `fields` into `draft` (the local address left out; an address with a credential in it is held in memory only). */
export function keepFields(draft: FormDraft<KeptField>, fields: DraftFields): void {
  draft.set("auth", fields.auth);
  for (const f of TEXT_FIELDS) draft.set(f, fields[f]);
}
