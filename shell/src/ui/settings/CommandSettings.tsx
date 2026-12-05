// Settings › This workspace › Commands: the command tool's limits and the retention of its saved
// output (see state/commandSettings.ts for the ranges). Built as the Activity retention is: the
// fields show the snapshot until the person types; Save checks them and sends one `settings.set`
// with what changed. `CommandSettings` is the card with the everyday fields; `CommandAdvanced` the
// long-tail limits, for the page's collapsed Advanced section.

import type { Workspace } from "@bindings/Workspace";
import { For, Show, createEffect, createSignal, on } from "solid-js";
import { messageOf, setSettings } from "../../state/client";
import {
  COMMAND_FIELDS,
  isDefault,
  saveCommands,
  type CommandDrafts,
  type CommandErrors,
  type CommandField,
  type CommandKey,
} from "../../state/commandSettings";
import { Button, Glyph, TextField } from "../lib";
import { NMAIN, NMETA } from "../look";
import { cs } from "./commandSettingsStrings";
import { CARD, NOTE_LINE, SETROW_STACK, WS_ACTIONS, WS_FIELD, WS_FIELD_ERROR, WS_UNIT } from "./look";

/** The id of the card, and the address fragment a link may use. */
export const COMMANDS_ANCHOR = "command-settings";

/** The fields of one group, in the page's order. */
const group = (name: CommandField["group"]) => COMMAND_FIELDS.filter((f) => f.group === name);

/** Words of a field, by its key. */
const labelOf = (key: CommandKey) => cs(`${key}.label`);
const hintOf = (key: CommandKey) => cs(`${key}.hint`);

function CommandForm(props: { workspace: Workspace; fields: readonly CommandField[]; id: string; action: string; title?: string; intro?: string }) {
  const saved = () => props.workspace.settings;
  const keys = () => props.fields.map((f) => f.key);
  const [drafts, setDrafts] = createSignal<CommandDrafts>({});
  const [errors, setErrors] = createSignal<CommandErrors>({});
  const [saveError, setSaveError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);

  // Another workspace in `?ws=`: what was typed for the previous one must not be saved to this one.
  createEffect(on(() => props.workspace.slug, () => {
    setDrafts({});
    setErrors({});
    setSaveError(null);
    setDone(null);
  }, { defer: true }));

  const text = (field: CommandField) => drafts()[field.key] ?? String(saved()[field.key]);
  const edit = (key: CommandKey, value: string) => {
    setDrafts({ ...drafts(), [key]: value });
    setDone(null);
    setSaveError(null);
  };

  const save = async (event: SubmitEvent) => {
    event.preventDefault();
    if (saving()) return;
    setSaveError(null);
    setDone(null);
    setSaving(true);
    const slug = props.workspace.slug;
    const outcome = await saveCommands(slug, keys(), drafts(), saved(), setSettings);
    setSaving(false);
    if (props.workspace.slug !== slug) return;
    switch (outcome.kind) {
      case "invalid":
        setErrors(outcome.errors);
        return;
      case "failed":
        setErrors({});
        setSaveError(messageOf(outcome.error));
        return;
      case "unchanged":
      case "saved":
        setErrors({});
        setDrafts({});
        setDone(outcome.kind === "saved" ? cs("saved") : cs("unchanged"));
    }
  };

  return (
    <form id={props.id} class={props.title ? CARD : "flex flex-col gap-3"} aria-label={props.title ? undefined : cs("advanced.title")} aria-labelledby={props.title ? `${props.id}-h` : undefined} novalidate onSubmit={(e) => void save(e)}>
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
          {(field) => {
            const id = `${props.id}-${field.key}`;
            return (
              <div class={SETROW_STACK}>
                <div class={NMAIN}>
                  <b id={`${id}-label`}>{labelOf(field.key)}</b>
                  <span class={NMETA} id={`${id}-hint`}>
                    {hintOf(field.key)} {cs("range", { min: field.min, max: field.max, default: field.default })}
                  </span>
                </div>
                <div class={WS_FIELD}>
                  <label class={WS_UNIT}>
                    <TextField
                      class="font-mono"
                      type="number"
                      inputmode="numeric"
                      min={field.min}
                      max={field.max}
                      step="1"
                      name={field.key}
                      data-setting={field.key}
                      aria-labelledby={`${id}-label`}
                      aria-describedby={errors()[field.key] ? `${id}-hint ${id}-error` : `${id}-hint`}
                      aria-invalid={errors()[field.key] ? "true" : undefined}
                      value={text(field)}
                      onInput={(v) => { edit(field.key, v); }}
                    />{" "}
                    {field.unit.many}
                  </label>
                  <Button
                    size="small"
                    disabled={isDefault(field, text(field))}
                    data-action={`reset-${field.key}`}
                    aria-label={cs("resetLabel", { field: labelOf(field.key) })}
                    onPress={() => { edit(field.key, String(field.default)); }}
                  >
                    {cs("reset")}
                  </Button>
                  <Show when={errors()[field.key]}>
                    {(m) => <p class={WS_FIELD_ERROR} id={`${id}-error`}>{m()}</p>}
                  </Show>
                </div>
              </div>
            );
          }}
        </For>
      </div>
      <div class={WS_ACTIONS}>
        <Button type="submit" tone="primary" size="large" disabled={saving()} data-action={props.action}>
          {saving() ? cs("saving") : cs("save")}
        </Button>
        <Show when={saveError()}>
          {(m) => <p class="text-xs text-bad-text" role="alert" data-save-error="">{cs("failed", { error: m() })}</p>}
        </Show>
        <output class="block text-xs text-muted">{done() ?? ""}</output>
      </div>
      <Show when={props.title}>
        <div class={NOTE_LINE}>
          <Glyph name="lock" />
          <span>{cs("note")}</span>
        </div>
      </Show>
    </form>
  );
}

/** The Commands card: run timeout and saved-output retention. */
export function CommandSettings(props: { workspace: Workspace }) {
  return (
    <CommandForm
      workspace={props.workspace}
      fields={group("main")}
      id={COMMANDS_ANCHOR}
      action="save-command-settings"
      title={cs("main.title")}
      intro={cs("main.intro")}
    />
  );
}

/** How many long-tail limits `CommandAdvanced` holds, for the Advanced section's hint. */
export const COMMAND_ADVANCED_COUNT = group("advanced").length;

/** The long-tail limits, the body of an `AdvancedSection` of the page's collapsed Advanced. */
export function CommandAdvanced(props: { workspace: Workspace }) {
  return (
    <CommandForm
      workspace={props.workspace}
      fields={group("advanced")}
      id="command-limits"
      action="save-command-limits"
    />
  );
}
