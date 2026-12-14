// Settings › Workspace › Limits › Activity: how long the plugins' Activity log is kept, by age and by
// count (MVP row 169; wiki: Providers › As built in the MVP: Settings › This workspace). A limits
// form (LimitsForm.tsx): the fields show the snapshot until the person types; Save checks them and
// sends one `settings.set` with what changed; the new values come back as the snapshot's patch.

import type { Workspace } from "@bindings/Workspace";
import { onMount } from "solid-js";
import { settingsHref } from "../../state/router";
import {
  DEFAULT_KEEP_DAYS,
  DEFAULT_MAX_ENTRIES,
  KEEP_DAYS_RANGE,
  MAX_ENTRIES_RANGE,
  saveRetention,
  type RetentionDrafts,
  type RetentionErrors,
} from "../../state/settingsForm";
import { Glyph } from "../lib";
import { gs } from "./generalStrings";
import { LimitRow, LimitsActions, createLimitsForm } from "./LimitsForm";
import { CARD, NOTE_LINE } from "./look";

/** The id of the card, and the address fragment the Activity pane links here with. */
const ANCHOR = "activity-retention";

/** Settings › Workspace › Limits, at this card, for the workspace `workspace` (its slug). */
export function activityRetentionHref(workspace: string): string {
  return `${settingsHref("workspace/limits", workspace)}#${ANCHOR}`;
}

export function ActivityRetention(props: { workspace: Workspace }) {
  const saved = () => props.workspace.settings;
  const form = createLimitsForm<RetentionDrafts, RetentionErrors>({
    slug: () => props.workspace.slug,
    blank: () => ({ drafts: { days: null, entries: null }, errors: { days: null, entries: null } }),
    save: (slug, drafts, request) => saveRetention(slug, drafts, saved(), request),
    doneText: (outcome) => gs(outcome),
  });

  // Reached from the Activity pane's link: brought into view, its first field focused.
  let firstField: HTMLInputElement | undefined;
  onMount(() => {
    if (window.location.hash !== `#${ANCHOR}`) return;
    firstField?.scrollIntoView({ block: "center" });
    firstField?.focus({ preventScroll: true });
  });

  const failed = () => {
    const m = form.saveError();
    return m === null ? null : gs("retention.failed", { message: m });
  };

  return (
    <form class={CARD} id={ANCHOR} aria-labelledby="retention-h" novalidate onSubmit={(e) => void form.submit(e)}>
      <div>
        <h2 id="retention-h">{gs("retention.title")}</h2>
        <p class="text-xs text-muted">{gs("retention.intro")}</p>
      </div>
      <div>
        <LimitRow
          ref={(el) => { firstField = el; }}
          id="keep-days"
          name="activityKeepDays"
          label={gs("retention.days.label")}
          hint={gs("retention.range", { min: KEEP_DAYS_RANGE.min, max: KEEP_DAYS_RANGE.max, default: DEFAULT_KEEP_DAYS })}
          unit={gs("retention.days.unit")}
          min={KEEP_DAYS_RANGE.min}
          max={KEEP_DAYS_RANGE.max}
          value={form.drafts().days ?? String(saved().activityKeepDays)}
          error={form.errors().days}
          onInput={(v) => { form.setDrafts({ ...form.drafts(), days: v }); }}
        />
        <LimitRow
          id="max-entries"
          name="activityMaxEntries"
          label={gs("retention.entries.label")}
          hint={gs("retention.range", { min: MAX_ENTRIES_RANGE.min, max: MAX_ENTRIES_RANGE.max, default: DEFAULT_MAX_ENTRIES })}
          unit={gs("retention.entries.unit")}
          min={MAX_ENTRIES_RANGE.min}
          max={MAX_ENTRIES_RANGE.max}
          value={form.drafts().entries ?? String(saved().activityMaxEntries)}
          error={form.errors().entries}
          onInput={(v) => { form.setDrafts({ ...form.drafts(), entries: v }); }}
        />
      </div>
      <p class="text-xs text-muted">{gs("retention.applies")}</p>
      <LimitsActions
        action="save-activity-retention"
        saving={form.saving()}
        save={gs("save")}
        savingText={gs("saving")}
        failed={failed()}
        done={form.done()}
      />
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{gs("retention.note")}</span>
      </div>
    </form>
  );
}
