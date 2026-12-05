// Settings › This workspace › Activity: how long the plugins' Activity log is kept, by age and by
// count (MVP row 169; wiki: Providers › As built in the MVP: Settings › This workspace). Built as
// the per-turn cap is: the fields show the snapshot until the person types; Save checks them and
// sends one `settings.set` with what changed; the new values come back as the snapshot's patch.

import type { Workspace } from "@bindings/Workspace";
import { Show, createEffect, createSignal, on, onMount } from "solid-js";
import { messageOf, setSettings } from "../../state/client";
import { settingsHref } from "../../state/router";
import {
  DEFAULT_KEEP_DAYS,
  DEFAULT_MAX_ENTRIES,
  KEEP_DAYS_RANGE,
  MAX_ENTRIES_RANGE,
  saveRetention,
  type RetentionErrors,
} from "../../state/settingsForm";
import { Button, Glyph, TextField } from "../lib";
import { CARD, NOTE_LINE, SETROW_STACK, WS_ACTIONS, WS_FIELD, WS_FIELD_ERROR, WS_UNIT } from "./look";
import { NMAIN, NMETA } from "../look";

const NO_ERRORS: RetentionErrors = { days: null, entries: null };

/** The id of the card, and the address fragment the Activity pane links here with. */
const ANCHOR = "activity-retention";

/** Settings › This workspace, at this card, for the workspace `workspace` (its slug). */
export function activityRetentionHref(workspace: string): string {
  return `${settingsHref("this-workspace", workspace)}#${ANCHOR}`;
}

export function ActivityRetention(props: { workspace: Workspace }) {
  const saved = () => props.workspace.settings;
  const [days, setDays] = createSignal<string | null>(null);
  const [entries, setEntries] = createSignal<string | null>(null);
  const [errors, setErrors] = createSignal<RetentionErrors>(NO_ERRORS);
  const [saveError, setSaveError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);

  // The page stays mounted when `?ws=` names another workspace: what was typed for the previous
  // one must not be saved to this one.
  createEffect(on(() => props.workspace.slug, () => {
    setDays(null);
    setEntries(null);
    setErrors(NO_ERRORS);
    setSaveError(null);
    setDone(null);
  }, { defer: true }));

  // Reached from the Activity pane's link: brought into view, its first field focused.
  let firstField: HTMLInputElement | undefined;
  onMount(() => {
    if (window.location.hash !== `#${ANCHOR}`) return;
    firstField?.scrollIntoView({ block: "center" });
    firstField?.focus({ preventScroll: true });
  });

  const save = async (event: SubmitEvent) => {
    event.preventDefault();
    if (saving()) return;
    setSaveError(null);
    setDone(null);
    setSaving(true);
    const slug = props.workspace.slug;
    const outcome = await saveRetention(slug, { days: days(), entries: entries() }, saved(), setSettings);
    setSaving(false);
    if (props.workspace.slug !== slug) return;
    switch (outcome.kind) {
      case "invalid":
        setErrors(outcome.errors);
        return;
      case "failed":
        setErrors(NO_ERRORS);
        setSaveError(messageOf(outcome.error));
        return;
      case "unchanged":
      case "saved":
        setErrors(NO_ERRORS);
        setDays(null);
        setEntries(null);
        setDone(outcome.kind === "saved" ? "Saved." : "Nothing to save: these are the values in use.");
    }
  };

  const edited = () => {
    setDone(null);
    setSaveError(null);
  };

  return (
    <form
      class={CARD}
      id={ANCHOR}
      aria-labelledby="retention-h"
      novalidate
      onSubmit={(e) => void save(e)}
    >
      <div>
        <h2 id="retention-h">Activity</h2>
        <p class="text-xs text-muted">
          How long the log of what this workspace's plugins reached (network, programs, secrets, files) is kept. The
          older entries go first; either limit removes them.
        </p>
      </div>
      <div>
        <div class={SETROW_STACK}>
          <div class={NMAIN}>
            <b id="keep-days-label">Keep Activity for (days)</b>
            <span class={NMETA} id="keep-days-hint">
              {KEEP_DAYS_RANGE.min} to {KEEP_DAYS_RANGE.max.toLocaleString("en-US")}. Default {DEFAULT_KEEP_DAYS}.
            </span>
          </div>
          <div class={WS_FIELD}>
            <label class={WS_UNIT}>
              <TextField
                ref={firstField}
                class="font-mono"
                type="number"
                inputmode="numeric"
                min={KEEP_DAYS_RANGE.min}
                max={KEEP_DAYS_RANGE.max}
                step="1"
                name="activityKeepDays"
                data-setting="activityKeepDays"
                aria-labelledby="keep-days-label"
                aria-describedby={errors().days ? "keep-days-hint keep-days-error" : "keep-days-hint"}
                aria-invalid={errors().days ? "true" : undefined}
                value={days() ?? String(saved().activityKeepDays)}
                onInput={(v) => { setDays(v); edited(); }}
              />{" "}
              days
            </label>
            <Show when={errors().days}>
              {(m) => <p class={WS_FIELD_ERROR} id="keep-days-error">{m()}</p>}
            </Show>
          </div>
        </div>
        <div class={SETROW_STACK}>
          <div class={NMAIN}>
            <b id="max-entries-label">Most Activity entries</b>
            <span class={NMETA} id="max-entries-hint">
              {MAX_ENTRIES_RANGE.min.toLocaleString("en-US")} to {MAX_ENTRIES_RANGE.max.toLocaleString("en-US")}.
              Default {DEFAULT_MAX_ENTRIES.toLocaleString("en-US")}.
            </span>
          </div>
          <div class={WS_FIELD}>
            <label class={WS_UNIT}>
              <TextField
                class="font-mono"
                type="number"
                inputmode="numeric"
                min={MAX_ENTRIES_RANGE.min}
                max={MAX_ENTRIES_RANGE.max}
                step="1"
                name="activityMaxEntries"
                data-setting="activityMaxEntries"
                aria-labelledby="max-entries-label"
                aria-describedby={errors().entries ? "max-entries-hint max-entries-error" : "max-entries-hint"}
                aria-invalid={errors().entries ? "true" : undefined}
                value={entries() ?? String(saved().activityMaxEntries)}
                onInput={(v) => { setEntries(v); edited(); }}
              />{" "}
              entries
            </label>
            <Show when={errors().entries}>
              {(m) => <p class={WS_FIELD_ERROR} id="max-entries-error">{m()}</p>}
            </Show>
          </div>
        </div>
      </div>
      <p class="text-xs text-muted">
        A change applies at once: entries beyond the new limits are removed. The Activity pane shows the newest 1000
        and loads older ones on demand.
      </p>
      <div class={WS_ACTIONS}>
        <Button type="submit" tone="primary" size="large" disabled={saving()} data-action="save-activity-retention">
          {saving() ? "Saving…" : "Save"}
        </Button>
        <Show when={saveError()}>
          {(m) => <p class="text-xs text-bad-text" role="alert" data-save-error="">The Activity settings were not saved: {m()}</p>}
        </Show>
        <output class="block text-xs text-muted">{done() ?? ""}</output>
      </div>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>Kept on this computer, in Papote's own database (SQLite), like the log itself.</span>
      </div>
    </form>
  );
}
