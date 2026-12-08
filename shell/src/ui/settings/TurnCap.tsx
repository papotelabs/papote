// Settings › This workspace › Per-turn cap (wiki: Providers › Per-turn cap): the most steps and the
// most cost one turn may take, on the shared limit form (LimitsForm.tsx): the fields show the
// snapshot's values until the person types; Save checks them (state/settingsForm.ts `saveCaps`)
// and sends one `settings.set` with what changed. The new values come back as the snapshot's
// patch, which the fields and the status bar both read.

import type { Workspace } from "@bindings/Workspace";
import { formatCost } from "../../state/format";
import { DEFAULT_MAX_COST, DEFAULT_MAX_STEPS, costText, saveCaps, type CapDrafts, type CapErrors } from "../../state/settingsForm";
import { Glyph } from "../lib";
import { LimitRow, LimitsActions, createLimitsForm } from "./LimitsForm";
import { lim } from "./limitStrings";
import { CARD, NOTE_LINE, WS_SB } from "./look";
import { RichText } from "./WithPart";
import { tw, twCount } from "./thisWorkspaceStrings";

export function TurnCap(props: { workspace: Workspace }) {
  const saved = () => props.workspace.settings;
  const form = createLimitsForm<CapDrafts, CapErrors>({
    slug: () => props.workspace.slug,
    blank: () => ({ drafts: { steps: null, cost: null }, errors: { steps: null, cost: null } }),
    save: (slug, drafts, request) => saveCaps(slug, drafts, saved(), request),
    doneText: (outcome) => lim(outcome),
  });
  const stepsText = () => form.drafts().steps ?? String(saved().maxStepsPerTurn);
  const costField = () => form.drafts().cost ?? costText(saved().maxCostPerTurn);
  const savedSteps = () => twCount("cap.stepsCount", saved().maxStepsPerTurn);
  const savedCost = () => formatCost(saved().maxCostPerTurn * 1_000_000);
  /** The unit after the steps field, in the plural form of what it holds. */
  const stepsUnit = () => twCount("cap.stepsUnit", Number(stepsText()) || 0);

  return (
    <form class={CARD} id="per-turn-cap" aria-labelledby="cap-h" novalidate onSubmit={(e) => void form.submit(e)}>
      <div>
        <h2 id="cap-h">{tw("cap.title")}</h2>
        <p class="text-xs text-muted">{tw("cap.intro")}</p>
      </div>
      <div>
        <LimitRow
          id="steps"
          name="maxStepsPerTurn"
          label={tw("cap.steps")}
          hint={tw("cap.stepsHint", { default: DEFAULT_MAX_STEPS })}
          unit={stepsUnit()}
          min={1}
          value={stepsText()}
          error={form.errors().steps}
          onInput={(v) => { form.setDrafts({ ...form.drafts(), steps: v }); }}
        />
        <LimitRow
          id="cost"
          name="maxCostPerTurn"
          label={tw("cap.cost")}
          fieldLabel={tw("cap.costLabel")}
          hint={tw("cap.costHint", { tool: "call_agent", default: formatCost(DEFAULT_MAX_COST * 1_000_000) })}
          currency={tw("cap.currency")}
          min={0}
          value={costField()}
          error={form.errors().cost}
          onInput={(v) => { form.setDrafts({ ...form.drafts(), cost: v }); }}
        />
      </div>
      <p class="text-xs text-muted">
        <RichText
          text={tw("cap.reached")}
          values={{ steps: savedSteps(), cost: savedCost() }}
          parts={{ continue: () => <b>{tw("cap.continue")}</b>, stop: () => <b>{tw("cap.stop")}</b> }}
        />
      </p>
      <LimitsActions
        action="save-turn-cap"
        saving={form.saving()}
        save={lim("save")}
        savingText={lim("saving")}
        failed={(() => { const m = form.saveError(); return m === null ? null : tw("cap.failed", { error: m }); })()}
        done={form.done()}
      />
      <p class="flex flex-wrap items-center gap-2 text-xs text-muted">
        {tw("cap.statusLead")}{" "}
        <span class={WS_SB} title={tw("cap.statusTitle")}>{tw("cap.status", { steps: savedSteps(), cost: savedCost() })}</span>
      </p>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{lim("note", { workspace: props.workspace.name, applies: tw("cap.applies") })}</span>
      </div>
    </form>
  );
}
