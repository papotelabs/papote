// Marketplace › Advanced's source forms, kept as the person left them (formDrafts.ts), on this
// machine: whether Add a source is open and its fields as typed, until added or cancelled, and an
// Edit dialog's fields, tied to its source. The root file picked is not kept (it is picked again);
// neither form has a credential field, and an address with one in it is not kept (keepableAddress).

import { remoteOn } from "../../state/experimental";
import { addKindsFor, firstAddKind, isAddKind, type AddForm } from "../../state/sourceAdd";
import { formDraft } from "./formDrafts";

/** A source's Edit dialog half typed: which source, its name and badge as typed; none once saved or closed. */
export const sourceEditDraft = formDraft(() => ({ workspace: null, form: "sources/edit" }), { source: "", name: "", badge: "" });

export const sourceAddDraft = formDraft(() => ({ workspace: null, form: "sources/add" }), {
  open: "", kind: "", address: "", rootFrom: "fetch", name: "", nameTouched: "", badge: "", channel: "stable",
});

/** The kept form, each field checked: a kind no longer offered is the first one. */
export function keptSourceForm(): AddForm {
  const d = sourceAddDraft;
  const kind = d.get("kind");
  const rootFrom = d.get("rootFrom");
  return {
    kind: isAddKind(kind) && addKindsFor(remoteOn()).includes(kind) ? kind : firstAddKind(remoteOn()),
    address: d.get("address"),
    rootFrom: rootFrom === "file" ? "file" : "fetch",
    rootFile: null,
    name: d.get("name"),
    badge: d.get("badge"),
    channel: d.get("channel") === "beta" ? "beta" : "stable",
  };
}
