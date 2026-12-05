// Settings › This workspace › Claude Code: the provider's three limits (see state/claudeSettings.ts
// for the ranges). Built as CommandSettings is: the fields show the snapshot until the person types;
// Save checks them and sends one `settings.set` with what changed.

import type { Workspace } from "@bindings/Workspace";
import { For, Show, createEffect, createSignal, on } from "solid-js";
import { messageOf, setSettings } from "../../state/client";
import {
  CLAUDE_FIELDS,
  isClaudeDefault,
  saveClaude,
  type ClaudeDrafts,
  type ClaudeErrors,
  type ClaudeField,
  type ClaudeKey,
} from "../../state/claudeSettings";
import { Button, Glyph, TextField } from "../lib";
import { NMAIN, NMETA } from "../look";
import { cls } from "./claudeSettingsStrings";
import { CARD, NOTE_LINE, SETROW_STACK, WS_ACTIONS, WS_FIELD, WS_FIELD_ERROR, WS_UNIT } from "./look";

/** The id of the card, and the address fragment a link may use. */
export const CLAUDE_ANCHOR = "claude-settings";

/** The Claude Code card: start timeout, silence timeout and process count. */
export function ClaudeSettings(props: { workspace: Workspace }) {
  const saved = () => props.workspace.settings;
  const [drafts, setDrafts] = createSignal<ClaudeDrafts>({});
  const [errors, setErrors] = createSignal<ClaudeErrors>({});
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

  const text = (field: ClaudeField) => drafts()[field.key] ?? String(saved()[field.key]);
  const edit = (key: ClaudeKey, value: string) => {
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
    const outcome = await saveClaude(slug, drafts(), saved(), setSettings);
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
        setDone(outcome.kind === "saved" ? cls("saved") : cls("unchanged"));
    }
  };

  return (
    <form id={CLAUDE_ANCHOR} class={CARD} aria-labelledby={`${CLAUDE_ANCHOR}-h`} novalidate onSubmit={(e) => void save(e)}>
      <div>
        <h2 id={`${CLAUDE_ANCHOR}-h`}>{cls("title")}</h2>
        <p class="text-xs text-muted">{cls("intro")}</p>
      </div>
      <div>
        <For each={CLAUDE_FIELDS}>
          {(field) => {
            const id = `${CLAUDE_ANCHOR}-${field.key}`;
            return (
              <div class={SETROW_STACK}>
                <div class={NMAIN}>
                  <b id={`${id}-label`}>{cls(`${field.key}.label`)}</b>
                  <span class={NMETA} id={`${id}-hint`}>
                    {cls(`${field.key}.hint`)} {cls("range", { min: field.min, max: field.max, default: field.default })}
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
                    disabled={isClaudeDefault(field, text(field))}
                    data-action={`reset-${field.key}`}
                    aria-label={cls("resetLabel", { field: cls(`${field.key}.label`) })}
                    onPress={() => { edit(field.key, String(field.default)); }}
                  >
                    {cls("reset")}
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
        <Button type="submit" tone="primary" size="large" disabled={saving()} data-action="save-claude-settings">
          {saving() ? cls("saving") : cls("save")}
        </Button>
        <Show when={saveError()}>
          {(m) => <p class="text-xs text-bad-text" role="alert" data-save-error="">{cls("failed", { error: m() })}</p>}
        </Show>
        <output class="block text-xs text-muted">{done() ?? ""}</output>
      </div>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{cls("note")}</span>
      </div>
    </form>
  );
}
