// A link's fields, as the add form and Edit draw them (mockup mcp-links/add.html, "The server" and
// "How it signs in"; wiki: "Add a server"): Name, ID (fixed once saved), Address, the confirmation
// of a local address when a Test met one, the authentication with its secret field and header
// name, and Advanced: the OAuth client id (for that kind) and the call timeout. Each refusal is shown under its field. Shared with the
// `link-mcp` card, which owns none of it.
//
// The secret is never in the form's state: its field is uncontrolled, and the caller reads it
// through `secretField` when it sends a request, then it stays only in the field.

import type { LocalAddress } from "@bindings/LocalAddress";
import { Show } from "solid-js";
import type { CheckedField } from "../../../state/mcpDraftCheck";
import type { DraftField, DraftFields } from "../../../state/mcpLinkRules";
import { Checkbox, TextField } from "../../lib";
import { Advanced } from "../Advanced";
import { CARD } from "../look";
import { AUTH_CHOICES, AuthFields, Field, type AuthWords, type SavedSecret } from "./AuthFields";
import { FORM, FULL, LOCAL } from "./look";
import { mcx } from "./mcpStrings";
import { secretReference } from "./McpRemove";

export type { SavedSecret };

export interface DraftFormProps {
  fields: DraftFields;
  errors: Partial<Record<DraftField | "form", string>>;
  onField: <K extends keyof DraftFields>(key: K, value: DraftFields[K]) => void;
  /** The focus left the name, the ID or the address: the caller checks it if it was edited. */
  onLeave: (key: CheckedField) => void;
  /** Editing a saved link: the id is fixed. */
  editing: boolean;
  /** The secret's field, for the caller to read when it sends. */
  secretField: (el: HTMLInputElement) => void;
  /** The secret was typed in. */
  onSecretInput: () => void;
  /** Editing: whether a secret is saved; `required` when it must be typed again. */
  saved: SavedSecret;
  secretRequired: boolean;
  onUnlock: () => void;
  /** A Test met this local address: ask to confirm it. */
  confirm: LocalAddress | null;
  disabled: boolean;
}

const AUTH_WORDS = {
  none: ["add.authNone", "add.authNoneDetail"],
  bearer: ["add.authBearer", "add.authBearerDetail"],
  header: ["add.authHeader", "add.authHeaderDetail"],
  oauth: ["add.authOauth", "add.authOauthDetail"],
} as const;

export function DraftForm(props: DraftFormProps) {
  const idPattern = () => `${props.fields.id || "id"}.<tool>`;
  // Made once: the radios are drawn per choice object, and new ones at each change of the ID (the
  // secret's hint names it) would draw the secret field again, empty.
  const choices = AUTH_CHOICES.map((a) => ({ value: a, label: mcx(AUTH_WORDS[a][0]), detail: mcx(AUTH_WORDS[a][1]) }));
  const words = (): AuthWords => ({
    choices,
    bearerSecret: mcx("add.token"),
    headerName: mcx("add.headerName"),
    headerSecret: mcx("add.headerValue"),
    secretHint: secretHint(props.secretRequired, props.saved, props.fields.id),
  });

  return (
    <>
      <section class={CARD} aria-labelledby="mcp-srv-h" data-mcp-form="server">
        <h2 id="mcp-srv-h">{mcx("add.server")}</h2>
        <div class={FORM}>
          <Field hint={mcx("add.nameHint")} {...(props.errors.name === undefined ? {} : { error: props.errors.name })}>
            {(attrs) => <TextField label={mcx("add.name")} value={props.fields.name} disabled={props.disabled} data-field="mcp-name" onInput={(v) => { props.onField("name", v); }} onBlur={() => { props.onLeave("name"); }} {...attrs} />}
          </Field>
          <Field
            hint={props.editing ? mcx("add.idFixed", { pattern: idPattern() }) : mcx("add.idHint", { pattern: idPattern(), dash: "-" })}
            {...(props.errors.id === undefined ? {} : { error: props.errors.id })}
          >
            {(attrs) => <TextField label={mcx("add.id")} class="font-mono" value={props.fields.id} disabled={props.disabled || props.editing} spellcheck={false} data-field="mcp-id" onInput={(v) => { props.onField("id", v); }} onBlur={() => { props.onLeave("id"); }} {...attrs} />}
          </Field>
          <Field
            class={FULL}
            hint={mcx("add.urlHint", { https: "https://", http: "http://", localhost: "localhost" })}
            {...(props.errors.url === undefined ? {} : { error: props.errors.url })}
          >
            {(attrs) => <TextField label={mcx("add.url")} type="url" class="font-mono" value={props.fields.url} disabled={props.disabled} spellcheck={false} inputmode="url" data-field="mcp-url" onInput={(v) => { props.onField("url", v); }} onBlur={() => { props.onLeave("url"); }} {...attrs} />}
          </Field>
          <Show when={props.confirm}>
            {(local) => (
              <div class={LOCAL} data-mcp-local={local().kind}>
                <p class="m-0 mbe-2 text-xs text-pending-text">{mcx("add.localAsk")}</p>
                <Checkbox
                  label={mcx("add.local", { address: local().address })}
                  checked={props.fields.localAddress === local().address}
                  disabled={props.disabled}
                  data-field="mcp-local"
                  onChange={(on) => { props.onField("localAddress", on ? local().address : null); }}
                />
              </div>
            )}
          </Show>
        </div>
      </section>

      <section class={CARD} aria-labelledby="mcp-auth-h" data-mcp-form="auth">
        <div>
          <h2 id="mcp-auth-h">{mcx("add.auth")}</h2>
          <p class="m-0 text-xs text-muted">{mcx("add.authLead")}</p>
        </div>
        <AuthFields
          heading={{ labelledBy: "mcp-auth-h" }}
          auth={props.fields.auth}
          headerName={props.fields.headerName}
          errors={props.errors}
          onAuth={(auth) => { props.onField("auth", auth); }}
          onHeaderName={(v) => { props.onField("headerName", v); }}
          secretField={props.secretField}
          onSecretInput={props.onSecretInput}
          disabled={props.disabled}
          words={words()}
          saved={props.saved}
          onUnlock={props.onUnlock}
          oauth={<p class={`${FULL} m-0 text-xs text-muted`} data-part="oauth-note">{mcx(props.editing ? "edit.oauthNote" : "add.oauthNote")}</p>}
        />
      </section>

      <Advanced hint={mcx(props.fields.auth === "oauth" ? "add.advancedOauth" : "add.advanced")} id="mcp-advanced" keep="mcp-form">
        <Show when={props.fields.auth === "oauth"}>
          <Field hint={mcx("add.clientIdHint")} {...(props.errors.clientId === undefined ? {} : { error: props.errors.clientId })}>
            {(attrs) => <TextField label={mcx("add.clientId")} class="font-mono" value={props.fields.clientId} disabled={props.disabled} spellcheck={false} autocomplete="off" maxLength={200} data-field="mcp-client-id" onInput={(v) => { props.onField("clientId", v); }} {...attrs} />}
          </Field>
        </Show>
        <Field hint={mcx("add.timeoutHint")} {...(props.errors.timeout === undefined ? {} : { error: props.errors.timeout })}>
          {(attrs) => <TextField label={mcx("add.timeout")} type="number" value={props.fields.timeout} disabled={props.disabled} data-field="mcp-timeout" onInput={(v) => { props.onField("timeout", v); }} {...attrs} />}
        </Field>
      </Advanced>
    </>
  );
}

/** Moves the focus to a checked field of the form drawn under `root`: the first one with a problem. */
export function focusDraftField(root: ParentNode | undefined, field: CheckedField): void {
  root?.querySelector<HTMLElement>(`[data-field="mcp-${field}"]`)?.focus();
}

/** The line under the secret: where it is kept, or that the saved one is kept, or must be typed again. */
function secretHint(required: boolean, saved: SavedSecret, id: string): string {
  if (required) return mcx("add.secretAgain");
  if (saved === "set") return mcx("add.secretKeep");
  return mcx("add.secretHint", { reference: secretReference(id || "<id>") });
}
