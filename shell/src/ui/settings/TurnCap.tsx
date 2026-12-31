// Settings › This workspace › Per-turn cap (wiki: Providers › Per-turn cap): the most steps and the
// most cost one turn may take, on the shared limit form (LimitsForm.tsx): the fields show the
// snapshot's values until the person types; Save checks them (state/settingsForm.ts `saveCaps`)
// and sends one `settings.set` with what changed. The new values come back as the snapshot's
// patch, which the fields and the status bar both read.

import type { Workspace } from "@bindings/Workspace";
import { Show } from "solid-js";
import { capIsSet, costText, saveCaps, type CapDrafts, type CapErrors } from "../../state/settingsForm";
import { Glyph } from "../lib";
import { LimitRow, LimitsActions, createLimitsForm } from "./LimitsForm";
import { lim } from "./limitStrings";
import { CARD, NOTE_LINE, WS_SB } from "./look";
import { RichText } from "./WithPart";
import { tw, twCount } from "./thisWorkspaceStrings";
import { capCostText, capStatusText, capStepsText } from "./turnCapText";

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
  const savedSteps = () => capStepsText(saved().maxStepsPerTurn);
  const savedCost = () => capCostText(saved().maxCostPerTurn);
  const stepsSet = () => capIsSet(saved().maxStepsPerTurn);
  const costSet = () => capIsSet(saved().maxCostPerTurn);
  /** What Continue once allows when only one limit caps: that limit's amount. */
  const onlyAmount = () => (stepsSet() ? savedSteps() : savedCost());
  const parts = { continue: () => <b>{tw("cap.continue")}</b>, stop: () => <b>{tw("cap.stop")}</b> };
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
          hint={tw("cap.stepsHint")}
          unit={stepsUnit()}
          min={0}
          value={stepsText()}
          error={form.errors().steps}
          onInput={(v) => { form.setDrafts({ ...form.drafts(), steps: v }); }}
        />
        <LimitRow
          id="cost"
          name="maxCostPerTurn"
          label={tw("cap.cost")}
          fieldLabel={tw("cap.costLabel")}
          hint={tw("cap.costHint", { tool: "call_agent" })}
          unit={tw("cap.costUnit")}
          decimal
          min={0}
          value={costField()}
          error={form.errors().cost}
          onInput={(v) => { form.setDrafts({ ...form.drafts(), cost: v }); }}
        />
      </div>
      <p class="text-xs text-muted" data-cap-reached="">
        <Show when={stepsSet() || costSet()} fallback={tw("cap.reachedNone")}>
          <Show
            when={stepsSet() && costSet()}
            fallback={<RichText text={tw("cap.reachedOne")} values={{ amount: onlyAmount() }} parts={parts} />}
          >
            <RichText text={tw("cap.reached")} values={{ steps: savedSteps(), cost: savedCost() }} parts={parts} />
          </Show>
        </Show>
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
        <span class={WS_SB} title={tw("cap.statusTitle")}>{capStatusText(saved())}</span>
      </p>
      <div class={NOTE_LINE}>
        <Glyph name="lock" />
        <span>{lim("note", { workspace: props.workspace.name, applies: tw("cap.applies") })}</span>
      </div>
    </form>
  );
}
