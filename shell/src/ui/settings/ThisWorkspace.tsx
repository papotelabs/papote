// Settings › This workspace: the avatar (AvatarCard, applied at once), the per-turn cap, the Activity retention, the folder and the commands
// the core's tool may run (wiki: Providers › Per-turn cap; Core tools and cards › Which programs:
// the grant; MVP rows 93, 96, 169, 176).
// The fields show the workspace snapshot's values until the person types; Save checks them and
// sends one `settings.set` with what changed. The new values come back as the snapshot's patch,
// which the fields and the status bar both read.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Show, createEffect, createSignal, on } from "solid-js";
import { messageOf, setSettings } from "../../state/client";
import { formatCost } from "../../state/format";
import {
  DEFAULT_MAX_COST,
  DEFAULT_MAX_STEPS,
  costText,
  saveCaps,
  type CapErrors,
} from "../../state/settingsForm";
import { ActivityRetention } from "./ActivityRetention";
import { AvatarCard } from "./AvatarCard";
import { CoreGrant } from "./CoreGrant";
import { IdleStop } from "./IdleStop";
import { Advanced, AdvancedSection } from "./Advanced";
import { COMMAND_ADVANCED_COUNT, CommandAdvanced, CommandSettings } from "./CommandSettings";
import { cs } from "./commandSettingsStrings";
import { ClaudeSettings } from "./ClaudeSettings";
import { WorkspaceFolder } from "./WorkspaceFolder";
import { WorkspaceScope } from "./WorkspaceScope";
import { Button, Glyph, TextField } from "../lib";
import { CARD, NOTE_LINE, PAGE_HEAD, PAGE_TITLE, SETROW_STACK, SETTINGS_MAIN, WS_ACTIONS, WS_FIELD, WS_FIELD_ERROR, WS_SB, WS_UNIT } from "./look";
import { NMAIN, NMETA } from "../look";

const NO_ERRORS: CapErrors = { steps: null, cost: null };

export function ThisWorkspace(props: { snapshot: WorkspaceSnapshot }) {
  const ws = () => props.snapshot.workspace;
  const saved = () => ws().settings;
  const [steps, setSteps] = createSignal<string | null>(null);
  const [cost, setCost] = createSignal<string | null>(null);
  const [errors, setErrors] = createSignal<CapErrors>(NO_ERRORS);
  const [saveError, setSaveError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  const [done, setDone] = createSignal<string | null>(null);

  // The page stays mounted when `?ws=` names another workspace: values typed and messages shown
  // for the previous one are dropped, so they cannot be saved to this one.
  createEffect(on(() => ws().slug, () => {
    setSteps(null);
    setCost(null);
    setErrors(NO_ERRORS);
    setSaveError(null);
    setDone(null);
  }, { defer: true }));

  const stepsText = () => steps() ?? String(saved().maxStepsPerTurn);
  const costField = () => cost() ?? costText(saved().maxCostPerTurn);
  const savedCost = () => formatCost(saved().maxCostPerTurn * 1_000_000);

  const save = async (event: SubmitEvent) => {
    event.preventDefault();
    if (saving()) return;
    setSaveError(null);
    setDone(null);
    setSaving(true);
    const slug = ws().slug;
    const outcome = await saveCaps(slug, { steps: steps(), cost: cost() }, saved(), setSettings);
    setSaving(false);
    // Switched to another workspace while the request ran: its answer is not about this page.
    if (ws().slug !== slug) return;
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
        // Back to showing the snapshot, which the backend's patch has updated.
        setSteps(null);
        setCost(null);
        setDone(outcome.kind === "saved" ? "Saved." : "Nothing to save: these are the values in use.");
    }
  };

  const edited = () => {
    setDone(null);
    setSaveError(null);
  };

  return (
    <div class={SETTINGS_MAIN}>
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>This workspace</h1>
          <WorkspaceScope workspace={ws()} />
        </div>
        <p>Settings that hold for {ws().name} alone. The other workspaces keep their own.</p>
      </div>

      <AvatarCard workspace={ws()} />

      <form class={CARD} id="per-turn-cap" aria-labelledby="cap-h" novalidate onSubmit={(e) => void save(e)}>
        <div>
          <h2 id="cap-h">Per-turn cap</h2>
          <p class="text-xs text-muted">
            Stops a runaway turn early, whatever the monthly budget says. Either limit reached, the running call or tool
            finishes, then the turn pauses on a card.
          </p>
        </div>
        <div>
          <div class={SETROW_STACK}>
            <div class={NMAIN}>
              <b id="steps-label">Max steps per turn</b>
              <span class={NMETA} id="steps-hint">One step is one model call. Default {DEFAULT_MAX_STEPS}.</span>
            </div>
            <div class={WS_FIELD}>
              <label class={WS_UNIT}>
                <TextField
                  class="font-mono"
                  type="number"
                  inputmode="numeric"
                  min="1"
                  step="1"
                  name="maxStepsPerTurn"
                  data-setting="maxStepsPerTurn"
                  aria-labelledby="steps-label"
                  aria-describedby={errors().steps ? "steps-hint steps-error" : "steps-hint"}
                  aria-invalid={errors().steps ? "true" : undefined}
                  value={stepsText()}
                  onInput={(v) => { setSteps(v); edited(); }}
                />{" "}
                steps
              </label>
              <Show when={errors().steps}>
                {(m) => <p class={WS_FIELD_ERROR} id="steps-error">{m()}</p>}
              </Show>
            </div>
          </div>
          <div class={SETROW_STACK}>
            <div class={NMAIN}>
              <b id="cost-label">Max cost per turn</b>
              <span class={NMETA} id="cost-hint">
                The turn's cost, agents it calls with <span class="font-mono">call_agent</span> included. Default{" "}
                {formatCost(DEFAULT_MAX_COST * 1_000_000)}.
              </span>
            </div>
            <div class={WS_FIELD}>
              <label class={WS_UNIT}>
                ${" "}
                <TextField
                  class="font-mono"
                  type="number"
                  inputmode="decimal"
                  min="0"
                  step="any"
                  name="maxCostPerTurn"
                  data-setting="maxCostPerTurn"
                  aria-label="Max cost per turn, in dollars"
                  aria-describedby={errors().cost ? "cost-hint cost-error" : "cost-hint"}
                  aria-invalid={errors().cost ? "true" : undefined}
                  value={costField()}
                  onInput={(v) => { setCost(v); edited(); }}
                />
              </label>
              <Show when={errors().cost}>
                {(m) => <p class={WS_FIELD_ERROR} id="cost-error">{m()}</p>}
              </Show>
            </div>
          </div>
        </div>
        <p class="text-xs text-muted">
          When one is reached: <b>Continue once</b> allows another {saved().maxStepsPerTurn} steps or {savedCost()};{" "}
          <b>Stop</b> ends the turn.
        </p>
        <div class={WS_ACTIONS}>
          <Button type="submit" tone="primary" size="large" disabled={saving()} data-action="save-turn-cap">
            {saving() ? "Saving…" : "Save"}
          </Button>
          <Show when={saveError()}>
            {(m) => <p class="text-xs text-bad-text" role="alert" data-save-error="">The cap was not saved: {m()}</p>}
          </Show>
          <output class="block text-xs text-muted">{done() ?? ""}</output>
        </div>
        <p class="flex flex-wrap items-center gap-2 text-xs text-muted">
          In the status bar:{" "}
          <span class={WS_SB} title="Papote: Settings › This workspace">
            Per-turn cap: {saved().maxStepsPerTurn} steps · {savedCost()}
          </span>
        </p>
        <div class={NOTE_LINE}>
          <Glyph name="lock" />
          <span>
            Kept on this computer, in Papote's own database (SQLite), not in {ws().name}'s files in git. A cloned
            repository cannot raise its own cap.
          </span>
        </div>
      </form>

      <IdleStop workspace={ws()} />

      <ActivityRetention workspace={ws()} />

      <CommandSettings workspace={ws()} />

      <ClaudeSettings workspace={ws()} />

      <WorkspaceFolder workspace={ws()} />

      <CoreGrant workspace={ws()} />

      {/* "Own working folder by default" is proposed and has no backend yet: only the command limits go here. */}
      <Advanced hint={cs("advanced.hint", { n: COMMAND_ADVANCED_COUNT })}>
        <AdvancedSection id="command-limits-section" title={cs("advanced.title")}>
          <CommandAdvanced workspace={ws()} />
        </AdvancedSection>
      </Advanced>
    </div>
  );
}
