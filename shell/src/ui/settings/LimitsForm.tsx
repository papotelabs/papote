// The numeric-limit forms of Settings › This workspace (the per-turn cap, Claude Code, Commands,
// Activity, the idle stop), built one way: the fields show the snapshot until the person types; Save checks the drafts
// and sends one `settings.set` with what changed (state/settingsForm.ts's `sendChecked`); the new
// values come back as the snapshot's patch. Another workspace in `?ws=` drops what was typed, so it
// is never saved to the wrong one.
//
// `createLimitsForm` holds a form's state and its Save; `LimitRow` draws one number field with its
// label, hint, unit, optional Reset and error; `LimitsActions` the Save button and its outcome;
// `LimitsForm` a whole card from a table of fields (Claude Code, Commands).

import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { For, Show, createEffect, createSignal, on, type Accessor, type JSX } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { messageOf, setSettings } from "../../state/client";
import type { SaveOutcome, SettingsRequest } from "../../state/settingsForm";
import { Button, Glyph, TextField } from "../lib";
import { NMAIN, NMETA } from "../look";
import { lim } from "./limitStrings";
import { limitRange, limitUnit, unitColumn } from "./limitText";
import { CARD, NOTE_LINE, SETROW_STACK, WS_ACTIONS, WS_FIELD, WS_POST, WS_PRE, WS_ROW_ERROR, WS_UNIT } from "./look";

/** What a form's Save does with the drafts, and what it shows: as the `save*` of the state modules. */
export interface LimitsFormOptions<D, E> {
  /** The workspace's slug now. */
  slug: Accessor<string>;
  /** The drafts and errors of a form nobody has typed in. */
  blank: () => { drafts: D; errors: E };
  save: (slug: string, drafts: D, request: SettingsRequest) => Promise<SaveOutcome<E>>;
  /** The line under Save once it went through, or found nothing changed. */
  doneText: (outcome: "saved" | "unchanged") => string;
}

export interface LimitsFormState<D, E> {
  drafts: Accessor<D>;
  /** Changes the drafts, clearing the last outcome. */
  setDrafts: (next: D) => void;
  errors: Accessor<E>;
  setErrors: (next: E) => void;
  /** Why the last Save failed. */
  saveError: Accessor<string | null>;
  saving: Accessor<boolean>;
  done: Accessor<string | null>;
  /** The form's `onSubmit`. */
  submit: (event: SubmitEvent) => Promise<void>;
}

export function createLimitsForm<D, E>(opts: LimitsFormOptions<D, E>): LimitsFormState<D, E> {
  const [drafts, setDraftsNow] = createSignal<D>(opts.blank().drafts);
  const [errors, setErrors] = createSignal<E>(opts.blank().errors);
  const [saveError, setSaveError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);

  const reset = () => {
    const blank = opts.blank();
    setDraftsNow(() => blank.drafts);
    setErrors(() => blank.errors);
  };
  // Another workspace in `?ws=`: what was typed for the previous one must not be saved to this one.
  createEffect(on(opts.slug, () => {
    reset();
    setSaveError(null);
    setDone(null);
  }, { defer: true }));

  const submit = async (event: SubmitEvent) => {
    event.preventDefault();
    if (saving()) return;
    setSaveError(null);
    setDone(null);
    setSaving(true);
    const slug = opts.slug();
    const outcome = await opts.save(slug, drafts(), setSettings);
    setSaving(false);
    if (opts.slug() !== slug) return;
    switch (outcome.kind) {
      case "invalid":
        setErrors(() => outcome.errors);
        return;
      case "failed":
        setErrors(() => opts.blank().errors);
        setSaveError(messageOf(outcome.error));
        return;
      case "unchanged":
      case "saved":
        reset();
        setDone(opts.doneText(outcome.kind));
    }
  };

  return {
    drafts,
    setDrafts: (next) => { setDraftsNow(() => next); setDone(null); setSaveError(null); },
    errors,
    setErrors: (next) => { setErrors(() => next); },
    saveError,
    saving,
    done,
    submit,
  };
}

/** One number field of a limits form, its ids from `id` (`<id>-label`, `-hint`, `-error`). */
export function LimitRow(props: {
  id: string;
  /** The setting's key: the field's `name` and `data-setting`. */
  name: string;
  label: string;
  hint: string;
  /** The unit after the field ("steps"); a money field has none, and its currency before it. */
  unit?: string;
  /** The currency before a money field ("$"), which takes decimals. */
  currency?: string;
  /** The field takes decimals without a currency before it (a cost in dollars or percent). */
  decimal?: boolean;
  /** The field's own name when its label does not say its unit ("Max cost per turn, in dollars"). */
  fieldLabel?: string;
  min: number;
  max?: number;
  value: string;
  error: string | null | undefined;
  onInput: (text: string) => void;
  /** Reset to the default, when the row has one: drawn only while the field holds another value. */
  reset?: { atDefault: boolean; label: string; text: string; onPress: () => void };
  ref?: (el: HTMLInputElement) => void;
}) {
  let input: HTMLInputElement | undefined;
  const decimal = () => props.decimal === true || props.currency !== undefined;
  return (
    <div class={SETROW_STACK}>
      <div class={NMAIN}>
        <b id={`${props.id}-label`}>{props.label}</b>
        <span class={NMETA} id={`${props.id}-hint`}>{props.hint}</span>
      </div>
      <div class={WS_FIELD}>
        {/* The currency and the unit each keep their width, so the fields of a card stand in one column. */}
        <label class={WS_UNIT}>
          <span class={WS_PRE}>{props.currency ?? ""}</span>
          <TextField
            ref={(el: HTMLInputElement) => { input = el; props.ref?.(el); }}
            class="font-mono"
            type="number"
            inputmode={decimal() ? "decimal" : "numeric"}
            min={props.min}
            max={props.max}
            step={decimal() ? "any" : "1"}
            name={props.name}
            data-setting={props.name}
            aria-labelledby={props.fieldLabel === undefined ? `${props.id}-label` : undefined}
            aria-label={props.fieldLabel}
            aria-describedby={props.error ? `${props.id}-hint ${props.id}-error` : `${props.id}-hint`}
            aria-invalid={props.error ? "true" : undefined}
            value={props.value}
            onInput={(v) => { props.onInput(v); }}
          />
          <span class={WS_POST}>{props.unit ?? ""}</span>
        </label>
        <Show when={props.reset?.atDefault === false ? props.reset : undefined}>
          {(r) => (
            // Gone once pressed: the focus goes to the field it reset.
            <Button size="small" data-action={`reset-${props.name}`} aria-label={r().label} onPress={() => { r().onPress(); input?.focus(); }}>
              {r().text}
            </Button>
          )}
        </Show>
      </div>
      <Show when={props.error}>
        {(m) => <p class={WS_ROW_ERROR} id={`${props.id}-error`} role="alert">{m()}</p>}
      </Show>
    </div>
  );
}

/** Save, why it failed, and what it did. */
export function LimitsActions(props: { action: string; saving: boolean; save: string; savingText: string; failed: string | null; done: string | null }) {
  return (
    <div class={WS_ACTIONS}>
      <Button type="submit" tone="primary" disabled={props.saving} data-action={props.action}>
        {props.saving ? props.savingText : props.save}
      </Button>
      <Show when={props.failed}>
        {(m) => <><p class="text-xs text-bad-text" role="alert" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Limits" message={m()} /></>}
      </Show>
      <output class="block text-xs text-muted">{props.done ?? ""}</output>
    </div>
  );
}

/** A field of a table-driven limits form (state/claudeSettings.ts, state/commandSettings.ts). */
export interface LimitField<K extends LimitKey> {
  key: K;
  min: number;
  max: number;
  default: number;
  unit: { one: string; many: string };
  /** What 0 means, in words ("no limit"), on a field that takes 0 beside its counts. */
  zero?: string;
}

/** A setting a table-driven form edits: a number of the workspace's settings. */
export type LimitKey = { [S in keyof WorkspaceSettings]: WorkspaceSettings[S] extends number ? S : never }[keyof WorkspaceSettings];

/** The words of a table-driven form's own catalogue; the rest are limitStrings.ts's. */
export type LimitWord = "failed" | "applies";

/** A card (with `title`) or a bare form (with `label`, inside a collapsed Advanced section) of number fields. */
export function LimitsForm<K extends LimitKey, F extends LimitField<K>>(props: {
  workspace: Workspace;
  fields: readonly F[];
  /** Whether a field's text is its default: Reset is then not drawn. */
  isDefault: (field: F, text: string) => boolean;
  id: string;
  action: string;
  title?: string;
  intro?: string;
  /** The bare form's accessible name. */
  label?: string;
  word: (key: LimitWord, values?: Record<string, string | number>) => string;
  labelOf: (key: K) => string;
  hintOf: (key: K) => string;
  save: (slug: string, drafts: Partial<Record<K, string | null>>, saved: WorkspaceSettings, request: SettingsRequest) => Promise<SaveOutcome<Partial<Record<K, string>>>>;
  children?: JSX.Element;
}) {
  const saved = () => props.workspace.settings;
  const form = createLimitsForm<Partial<Record<K, string | null>>, Partial<Record<K, string>>>({
    slug: () => props.workspace.slug,
    blank: () => ({ drafts: {}, errors: {} }),
    save: (slug, drafts, request) => props.save(slug, drafts, saved(), request),
    doneText: (outcome) => lim(outcome),
  });
  const text = (field: F) => form.drafts()[field.key] ?? String(saved()[field.key]);
  const edit = (key: K, value: string) => { form.setDrafts({ ...form.drafts(), [key]: value }); };

  return (
    <form
      id={props.id}
      class={props.title ? CARD : "flex flex-col gap-3"}
      aria-label={props.title ? undefined : props.label}
      aria-labelledby={props.title ? `${props.id}-h` : undefined}
      style={{ "--ws-post": unitColumn(props.fields) }}
      novalidate
      onSubmit={(e) => void form.submit(e)}
    >
      <Show when={props.title}>
        {(title) => (
          <div>
            <h2 id={`${props.id}-h`}>{title()}</h2>
            <p class="text-xs text-muted">{props.intro}</p>
          </div>
        )}
      </Show>
      <div>
        <For each={props.fields}>
          {(field) => (
            <LimitRow
              id={`${props.id}-${field.key}`}
              name={field.key}
              label={props.labelOf(field.key)}
              hint={`${props.hintOf(field.key)} ${limitRange(field)}`}
              unit={limitUnit(field, text(field))}
              min={field.min}
              max={field.max}
              value={text(field)}
              error={form.errors()[field.key]}
              onInput={(v) => { edit(field.key, v); }}
              reset={{
                atDefault: props.isDefault(field, text(field)),
                label: lim("resetLabel", { field: props.labelOf(field.key) }),
                text: lim("reset"),
                onPress: () => { edit(field.key, String(field.default)); },
              }}
            />
          )}
        </For>
      </div>
      {props.children}
      <LimitsActions
        action={props.action}
        saving={form.saving()}
        save={lim("save")}
        savingText={lim("saving")}
        failed={(() => { const m = form.saveError(); return m === null ? null : props.word("failed", { error: m }); })()}
        done={form.done()}
      />
      <Show when={props.title}>
        <div class={NOTE_LINE}>
          <Glyph name="lock" />
          <span>{lim("note", { workspace: props.workspace.name, applies: props.word("applies") })}</span>
        </div>
      </Show>
    </form>
  );
}
