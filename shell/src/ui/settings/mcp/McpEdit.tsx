// Edit a link (wiki: "Row" › Edit; `mcp.update`): its fields in the add form's layout, the id fixed.
// The saved secret is kept unless one is typed; a new origin or a new kind of authentication that
// takes one needs it typed again (the server refuses the update without). A local address the
// server met is asked about beside the address, and Save sends it confirmed. On an OAuth link, a
// new address, kind or client id signs it out (the server clears its tokens): its note says so.
// Save first checks the name and the address as the add form does (state/mcpDraftCheck.ts). What is
// typed is kept for this link until saved or cancelled, and the form comes back open with it
// (mcpKept.ts, McpDetail.tsx); the secret never is.

import type { LocalAddress } from "@bindings/LocalAddress";
import type { McpLinkView } from "@bindings/McpLinkView";
import { Show, createEffect, createSignal, on, untrack } from "solid-js";
import { InvestigateError } from "../../InvestigateButton";
import { createStore } from "solid-js/store";
import { messageOf } from "../../../state/client";
import { CHECKED_FIELDS, draftProblems, fieldProblem, firstProblem, type CheckedField } from "../../../state/mcpDraftCheck";
import { draftOf, editNeedsSecret, fieldOfInvalid, fieldsOf, mcpRefusalOf, takesSecret, type DraftField, type DraftFields } from "../../../state/mcpLinkRules";
import { updateLink } from "../../../state/mcpLinks";
import { askUnlock } from "../../../state/unlockPrompt";
import { Button, Glyph } from "../../lib";
import { DraftForm, focusDraftField, type SavedSecret } from "./DraftForm";
import { lockedOpensPrompt, mcpErrorText } from "./McpParts";
import { FOOT } from "./look";
import { mcx, problemText } from "./mcpStrings";
import { keepFields, keptFields, mcpEditDraft } from "./mcpKept";

/** The page's anchor for Edit: the row menu's Edit and Set token… lead there. */
export const MCP_EDIT_ANCHOR = "mcp-edit";

/** Whether the secret this link's authentication takes is saved; `locked` while the store is. */
export function savedSecret(link: McpLinkView): SavedSecret {
  if (!takesSecret(link.auth)) return null;
  if (link.secrets === null) return "locked";
  const set = link.auth === "bearer" ? link.secrets.token : link.secrets.header;
  return set ? "set" : "unset";
}

export function McpEdit(props: { link: McpLinkView; workspaceName: string; onDone: () => void }) {
  // A copy: the link is a live proxy of the topic, and the form starts from it as it is now, or from
  // what was typed for this link and kept (mcpKept.ts): never the secret nor the local address confirmed.
  const saved = () => fieldsOf(props.link);
  const [fields, setFields] = createStore<DraftFields>(untrack(() => keptFields(mcpEditDraft, saved(), mcpEditDraft.get("link") === props.link.id)));
  createEffect(on(() => ({ ...fields }), (now) => {
    const base = saved();
    if (JSON.stringify({ ...now, localAddress: null }) === JSON.stringify({ ...base, localAddress: null })) { mcpEditDraft.clear(); return; }
    mcpEditDraft.set("link", props.link.id);
    keepFields(mcpEditDraft, now);
  }, { defer: true }));
  /** Saved or cancelled: the draft goes. */
  const done = () => { mcpEditDraft.clear(); props.onDone(); };
  const [errors, setErrors] = createStore<Partial<Record<DraftField | "form", string>>>({});
  const [busy, setBusy] = createSignal(false);
  const [confirm, setConfirm] = createSignal<LocalAddress | null>(null);
  let root: HTMLDivElement | undefined;
  let secretEl: HTMLInputElement | undefined;

  const onField = <K extends keyof DraftFields>(key: K, value: DraftFields[K]) => {
    setFields(key, value);
    if (key === "url") { setFields("localAddress", null); setConfirm(null); }
    setErrors({ [key]: undefined, form: undefined });
  };
  /** The form's own check of a field left (the id is fixed, so never checked): its problem in words, or none. */
  const onLeave = (key: CheckedField) => {
    const problem = fieldProblem(key, fields, null);
    if (problem !== null) setErrors(key, problemText(problem, fields));
  };
  const required = () => editNeedsSecret(props.link, fields);

  const save = async () => {
    if (busy()) return;
    setErrors({ id: undefined, name: undefined, url: undefined, headerName: undefined, clientId: undefined, secret: undefined, timeout: undefined, form: undefined });
    // The name and the address first, here: every problem at its field, the first one focused, nothing sent.
    const found = draftProblems(fields, null);
    const bad = firstProblem(found);
    if (bad !== null) {
      for (const field of CHECKED_FIELDS) if (found[field] !== undefined) setErrors(field, problemText(found[field], fields));
      focusDraftField(root, bad);
      return;
    }
    setBusy(true);
    try {
      await updateLink(draftOf(fields, secretEl?.value ?? ""));
      if (secretEl) secretEl.value = "";
      setConfirm(null);
      done();
    } catch (err) {
      const refusal = mcpRefusalOf(err);
      if (refusal?.reason === "needs-confirmation") {
        setConfirm(refusal.local);
      } else if (lockedOpensPrompt(err, props.workspaceName)) {
        setErrors("form", messageOf(err));
      } else {
        setErrors(fieldOfInvalid(err) ?? "form", mcpErrorText(err, props.workspaceName, messageOf));
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="flex flex-col gap-4" id={MCP_EDIT_ANCHOR} data-mcp-section="edit" ref={(el) => { root = el; }}>
      <h2 class="text-md">{mcx("detail.editTitle", { name: props.link.name })}</h2>
      <DraftForm
        fields={fields}
        errors={errors}
        onField={onField}
        onLeave={onLeave}
        editing
        secretField={(el) => { secretEl = el; }}
        onSecretInput={() => { setErrors("secret", undefined); }}
        saved={savedSecret(props.link)}
        secretRequired={required()}
        onUnlock={() => { askUnlock({ workspace: props.workspaceName }); }}
        confirm={confirm()}
        disabled={busy()}
      />
      <Show when={errors.form}>
        {(m) => <><p class="m-0 text-sm text-bad-text" role="alert"><Glyph name="circle-alert" /> {m()}</p><InvestigateError surface="settings" area="MCP servers: edit a link" message={m()} details={{ Link: props.link.id }} /></>}
      </Show>
      <div class={FOOT}>
        <Button emphasis="low" disabled={busy()} data-action="mcp-edit-cancel" onPress={done}>{mcx("add.cancel")}</Button>
        <Button tone="primary" disabled={busy()} aria-busy={busy()} data-action="mcp-edit-save" onPress={() => void save()}>
          {busy() ? mcx("detail.saving") : mcx("detail.save")}
        </Button>
      </div>
    </div>
  );
}
