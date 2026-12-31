// The numeric-limit forms of Settings › This workspace (the per-turn cap, Claude Code, Commands,
// Messages, Activity, the idle stop), built one way, each field saved on its own
// (state/fieldSaves.ts): a field shows the snapshot until the person types; leaving it or Enter
// checks it as `settings.set` will (the form's `save*` of state/settingsForm.ts and the like, given
// that field alone) and sends what changed; Escape puts back the value in use; a switch (Never) or
// Reset sends at once. The new values come back as the snapshot's patch. A field refused for a rule
// across two (the command head below its result lines) is tried again once the other one is saved.
// Another workspace in `?ws=` first sends what was typed to the workspace it was typed for.
//
// `createLimitsForm` holds a form's state and its saves; `LimitRow` draws one number field with its
// label, hint, unit, optional Reset and error; `LimitsForm` a whole card from a table of fields
// (Claude Code, Commands, Messages). SaveStatus says Saving… and Saved.

import type { Workspace } from "@bindings/Workspace";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { For, Show, type Accessor, type JSX } from "solid-js";
import { RpcFailure, codes } from "../../api/rpc";
import { messageOf, setSettings } from "../../state/client";
import { createFieldSaves, type FieldOutcome } from "../../state/fieldSaves";
import type { SaveOutcome, SettingsRequest } from "../../state/settingsForm";
import { Button, Glyph, TextField } from "../lib";
import { NMAIN, NMETA } from "../look";
import { commitKeys } from "./commitKeys";
import { lim } from "./limitStrings";
import { limitRange, limitUnit, unitColumn } from "./limitText";
import { CARD, NOTE_LINE, SETROW_STACK, WS_FIELD, WS_POST, WS_PRE, WS_ROW_ERROR, WS_UNIT } from "./look";
import { SaveStatus, lostToast } from "./SaveStatus";
import { sst } from "./saveStatusStrings";

/** A form's drafts: per field, what was typed (or ticked), or null while it shows the value in use. */
export type LimitDrafts = Record<string, string | boolean | null | undefined>;
/** The drafts with a value each, as one field's commit holds it. */
type Typed<D> = { [Q in keyof D]-?: NonNullable<D[Q]> };

/** Where a form's saves go: the workspace, its name and its settings as they were then. */
interface Place {
  slug: string;
  name: string;
  settings: WorkspaceSettings;
}

export interface LimitsFormOptions<D extends LimitDrafts> {
  workspace: Accessor<Workspace>;
  /** The drafts of a form nobody typed in. */
  blank: D;
  /** Checks `drafts` (one field set, the others as `blank`) against `saved` and sends what changed through `request`. */
  save: (slug: string, drafts: D, saved: WorkspaceSettings, request: SettingsRequest) => Promise<SaveOutcome<Partial<Record<keyof D & string, string | null>>>>;
  /** A field's name, for a save said in a toast once the page moved to another workspace. */
  labelOf: (key: keyof D & string) => string;
}

/** A `save*` outcome as one field's: its own error, a refusal of the server's (-32602) as the field's. */
function fieldOutcome(key: string, outcome: SaveOutcome<Partial<Record<string, string | null>>>): FieldOutcome {
  switch (outcome.kind) {
    case "invalid": {
      const error = outcome.errors[key] ?? Object.values(outcome.errors).find((e) => typeof e === "string") ?? "";
      return { kind: "invalid", error };
    }
    case "failed":
      return outcome.error instanceof RpcFailure && outcome.error.code === codes.invalidParams
        ? { kind: "refused", error: outcome.error.message }
        : { kind: "failed", error: messageOf(outcome.error) };
    default:
      return outcome;
  }
}

export function createLimitsForm<D extends LimitDrafts>(opts: LimitsFormOptions<D>) {
  return createFieldSaves<Typed<D>, Place, WorkspaceSettings>({
    place: () => { const w = opts.workspace(); return { slug: w.slug, name: w.name, settings: { ...w.settings } }; },
    samePlace: (a, b) => a.slug === b.slug,
    valuesOf: (p) => p.settings,
    retryRefused: true,
    save: async (key, draft, at) => {
      const drafts: D = { ...opts.blank, [key]: draft };
      const outcome = await opts.save(at.place.slug, drafts, at.values, (slug, patch) => at.send(patch, () => setSettings(slug, patch)));
      return fieldOutcome(key, outcome);
    },
    lost: (key, error, place) => {
      lostToast(`${place.slug}:${key}`, sst("lost", { field: opts.labelOf(key), workspace: place.name, reason: error }), error);
    },
  });
}

export type LimitsFormState<D extends LimitDrafts> = ReturnType<typeof createLimitsForm<D>>;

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
  /** The field was left, or Enter pressed: what was typed is saved. */
  onCommit: () => void;
  /** Escape: the value in use is shown again; false when it was shown already. */
  onRevert: () => boolean;
  /** Reset to the default, when the row has one: drawn only while the field holds another value. */
  reset?: { atDefault: boolean; label: string; text: string; onPress: () => void };
  ref?: (el: HTMLInputElement) => void;
}) {
  let input: HTMLInputElement | undefined;
  const decimal = () => props.decimal === true || props.currency !== undefined;
  // eslint-disable-next-line solid/reactivity -- read in the field's blur and key handlers
  const keys = commitKeys(() => { props.onCommit(); }, () => props.onRevert());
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
            onBlur={keys.onBlur}
            onKeyDown={keys.onKeyDown}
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
  const form = createLimitsForm<Partial<Record<K, string | null>>>({
    workspace: () => props.workspace,
    blank: {},
    save: (slug, drafts, saved, request) => props.save(slug, drafts, saved, request),
    labelOf: (key) => props.labelOf(key),
  });
  const text = (field: F) => form.draft(field.key) ?? String(form.values()[field.key]);

  return (
    <form
      id={props.id}
      class={props.title ? CARD : "flex flex-col gap-3"}
      aria-label={props.title ? undefined : props.label}
      aria-labelledby={props.title ? `${props.id}-h` : undefined}
      style={{ "--ws-post": unitColumn(props.fields) }}
      novalidate
      onSubmit={(e) => { e.preventDefault(); }}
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
              error={form.error(field.key)}
              onInput={(v) => { form.edit(field.key, v); }}
              onCommit={() => { form.commit(field.key); }}
              onRevert={() => form.revert(field.key)}
              reset={{
                atDefault: props.isDefault(field, text(field)),
                label: lim("resetLabel", { field: props.labelOf(field.key) }),
                text: lim("reset"),
                onPress: () => { form.set(field.key, String(field.default)); },
              }}
            />
          )}
        </For>
      </div>
      {props.children}
      <SaveStatus
        status={form.status()}
        failed={(() => { const m = form.failed(); return m === null ? null : props.word("failed", { error: m }); })()}
        area="Limits"
        data-save-status={props.id}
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
