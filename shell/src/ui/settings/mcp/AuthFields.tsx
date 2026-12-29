// How a link signs in: the kind radios and, under the kind that takes them, the header name and
// the secret field. The settings form (DraftForm) and the `link-mcp` card both draw it, each with
// its own words and layout (`compact` is the card's narrower one).
//
// The secret is never in state: its field is uncontrolled and the caller reads it through
// `secretField`. A refusal shows under its field; a locked store disables the field and offers to
// unlock it.

import type { LinkAuth } from "@bindings/LinkAuth";
import { Show, createUniqueId, untrack, type JSX } from "solid-js";
import { Badge, Button, RadioGroup, TextField, type FullChoice } from "../../lib";
import { FieldNote, noteAttrs } from "../../lib/FieldNote";
import { AUTH_SUB, FULL, SECRET_ROW } from "./look";
import { mcx } from "./mcpStrings";

/** Whether a saved secret is there to keep (edit), unknown (store locked), or none (add). */
export type SavedSecret = "set" | "unset" | "locked" | null;

export const AUTH_CHOICES: readonly LinkAuth[] = ["none", "bearer", "header", "oauth"];

const COMPACT_SUB = "flex flex-col gap-2 [&_.ui-text-field]:inline-full";

/** What ties a field to its note, read as the note changes. */
export interface FieldAttrs {
  readonly "aria-describedby": string | undefined;
  readonly "aria-invalid": "true" | undefined;
}

/**
 * A labelled text field and its hint or refusal underneath. The field is made once: its
 * attributes follow the note, so a hint or a refusal that changes while the person types (the
 * ID's hint names its tools as it is typed) does not draw the field again and take its focus.
 */
export function Field(props: { hint?: string; error?: string; class?: string; children: (attrs: FieldAttrs) => JSX.Element }) {
  const id = createUniqueId();
  const notes = () => ({ ...(props.hint === undefined ? {} : { hint: props.hint }), ...(props.error === undefined ? {} : { error: props.error }) });
  const attrs: FieldAttrs = {
    get "aria-describedby"() { return noteAttrs(`${id}-note`, notes())["aria-describedby"]; },
    get "aria-invalid"() { return noteAttrs(`${id}-note`, notes())["aria-invalid"]; },
  };
  return (
    <div class={`flex min-inline-0 flex-col gap-1 ${props.class ?? ""}`}>
      {untrack(() => props.children(attrs))}
      <FieldNote id={`${id}-note`} {...notes()} />
    </div>
  );
}

/** The words that differ between the form and the card. */
export interface AuthWords {
  choices: readonly FullChoice[];
  /** The bearer token's field label. */
  bearerSecret: string;
  headerName: string;
  headerPlaceholder?: string;
  /** The header kind's secret field label. */
  headerSecret: string;
  /** The line under the secret field when it has no refusal. */
  secretHint: string;
}

export interface AuthFieldsProps {
  auth: LinkAuth;
  headerName: string;
  errors: { secret?: string; headerName?: string };
  onAuth: (auth: LinkAuth) => void;
  onHeaderName: (name: string) => void;
  secretField: (el: HTMLInputElement) => void;
  onSecretInput: () => void;
  disabled: boolean;
  words: AuthWords;
  /** The radios' name: a visible heading's `id`, or a label. */
  heading: { labelledBy: string } | { label: string };
  /** The card's narrower layout (stacked, no grid). */
  compact?: boolean;
  /** Editing: whether a secret is saved. */
  saved?: SavedSecret;
  onUnlock?: () => void;
  /** Drawn under the OAuth option (its note, one string in the caller). */
  oauth?: JSX.Element;
}

export function AuthFields(props: AuthFieldsProps) {
  const saved = (): SavedSecret => props.saved ?? null;
  const full = () => (props.compact === true ? "" : FULL);

  // The label is read by the field, not here: the caller's words change as the ID is typed, and
  // a secret field drawn again would lose the secret typed in it.
  const secret = (label: () => string) => (
    <Field
      class={full()}
      hint={props.words.secretHint}
      {...(props.errors.secret === undefined ? {} : { error: props.errors.secret })}
    >
      {(attrs) => (
        <div class={SECRET_ROW}>
          <TextField
            ref={props.secretField}
            label={label()}
            type="password"
            {...(props.compact === true ? { class: "font-mono" } : {})}
            autocomplete="off"
            spellcheck={false}
            disabled={props.disabled || saved() === "locked"}
            data-field="mcp-secret"
            onInput={() => { props.onSecretInput(); }}
            {...attrs}
          />
          <Show when={saved() === "set"}><Badge tone="success">{mcx("detail.secretSet")}</Badge></Show>
          <Show when={saved() === "locked"}>
            <Button data-action="unlock-secret" onPress={() => { props.onUnlock?.(); }}>{mcx("detail.unlock")}</Button>
          </Show>
        </div>
      )}
    </Field>
  );

  const sub = (option: FullChoice) => (
    <Show when={option.value === props.auth && option.value !== "none" && (option.value !== "oauth" || props.oauth !== undefined)}>
      <div class={props.compact === true ? COMPACT_SUB : AUTH_SUB} data-auth-fields={option.value}>
        <Show when={option.value === "bearer"}>{secret(() => props.words.bearerSecret)}</Show>
        <Show when={option.value === "header"}>
          <Field class={full()} {...(props.errors.headerName === undefined ? {} : { error: props.errors.headerName })}>
            {(attrs) => (
              <TextField
                label={props.words.headerName}
                class="font-mono"
                {...(props.words.headerPlaceholder === undefined ? {} : { placeholder: props.words.headerPlaceholder })}
                value={props.headerName}
                disabled={props.disabled}
                spellcheck={false}
                data-field="mcp-header-name"
                onInput={(v) => { props.onHeaderName(v); }}
                {...attrs}
              />
            )}
          </Field>
          {secret(() => props.words.headerSecret)}
        </Show>
        <Show when={option.value === "oauth"}>{props.oauth}</Show>
      </div>
    </Show>
  );

  return (
    <RadioGroup
      {...("labelledBy" in props.heading ? { "aria-labelledby": props.heading.labelledBy } : {})}
      {...("label" in props.heading ? { label: props.heading.label } : {})}
      value={props.auth}
      options={[...props.words.choices]}
      disabled={props.disabled}
      data-field="mcp-auth"
      onChange={(v) => {
        const auth = AUTH_CHOICES.find((a) => a === v);
        if (auth !== undefined) props.onAuth(auth);
      }}
      after={sub}
    />
  );
}
