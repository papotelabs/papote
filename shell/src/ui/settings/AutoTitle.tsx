// Settings › General › Auto title (wiki: Conversations and agents › Auto title): whether a model
// names a new conversation after its first message, and which one: a tier (Fast by default) or an
// exact model of a provider offered now (the list the agent chip offers, state/choices.ts).
// Instance-wide and not tied to the Updates flag, as New workspaces. A change is saved at once
// (`general.set`), as Appearance's; a refused one shows the server's message under the rows and the
// controls go back to what is saved. The mockup does not draw this card.

import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import { Show, createMemo, createSignal, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { autoTitleModelOptions, modelKey, modelOfKey, saveAutoTitle, type AutoTitleModelOption } from "../../state/autoTitle";
import { choices } from "../../state/choices";
import { autoTitleModel, generalLoad, generalView, loadGeneral, setAutoTitle, setAutoTitleModel, startGeneral } from "../../state/generalSettings";
import { tierName } from "../../state/tiers";
import { Button, Select, SwitchControl, type Choice } from "../lib";
import { NMAIN, NMETA } from "../look";
import { CARD, SETROW, SETROW_STACK, WS_ACTIONS, WS_SELECT_WIDE } from "./look";
import { att } from "./autoTitleStrings";

/** An option's words: a tier by its name, an exact model by its provider and its own. */
function choiceOf(option: AutoTitleModelOption): Choice {
  if (option.kind === "tier") {
    const tier = tierName(option.tier);
    return { value: option.key, label: option.isDefault ? att("model.tierDefault", { tier }) : tier, group: att("model.tiers") };
  }
  const names = { provider: option.provider, model: option.label };
  return { value: option.key, label: att(option.offered ? "model.exact" : "model.gone", names), group: att("model.exacts") };
}

export function AutoTitle() {
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);
  /** Counts the changes sent: only the last one's outcome is said. */
  let sent = 0;
  let select: HTMLSelectElement | undefined;

  const loadError = () => {
    const l = generalLoad();
    return l.status === "error" ? l.message : null;
  };
  // Listed again only when the providers' models or the saved model change, not on each read.
  const options = createMemo(() => autoTitleModelOptions(choices.options, autoTitleModel()));
  const modelChoices = createMemo(() => options().map(choiceOf));

  onMount(startGeneral);

  const save = async (send: () => Promise<GeneralSettingsView>) => {
    const mine = ++sent;
    setError(null);
    setSaving(true);
    const outcome = await saveAutoTitle(send);
    if (mine !== sent) return;
    setSaving(false);
    if (outcome.kind === "failed") setError(outcome.message);
    // A refused model leaves the select on what is saved.
    const saved = autoTitleModel();
    if (select && saved) select.value = modelKey(saved);
  };

  return (
    <section class={CARD} id="auto-title" aria-labelledby="at-h" aria-busy={saving()} data-settings-card="auto-title">
      <h2 id="at-h">{att("title")}</h2>
      <Show when={generalLoad().status === "loading"}>
        <output class={`${NMETA} block`}>{att("loading")}</output>
      </Show>
      <Show when={loadError()}>
        {(message) => (
          <div class={WS_ACTIONS}>
            <p class="text-xs text-bad-text" role="alert">{att("loadFailed", { message: message() })}</p>
            <InvestigateError surface="settings" area="Automatic titles" message={att("loadFailed", { message: message() })} />
            <Button size="large" data-action="retry-auto-title" onPress={() => void loadGeneral()}>{att("retry")}</Button>
          </div>
        )}
      </Show>
      <Show when={generalView()}>
        {(view) => (
          <div>
            <div class={SETROW}>
              <div class={NMAIN}>
                <b id="at-switch-label">{att("switch.label")}</b>
                <span class={NMETA} id="at-switch-hint">{att("switch.hint")}</span>
              </div>
              {/* Not disabled while a change is on its way (it would lose the focus): a press then is ignored. */}
              <SwitchControl
                labelHidden
                label={att("switch.label")}
                data-setting="autoTitle"
                aria-describedby="at-switch-hint"
                checked={view().autoTitle}
                onChange={(on) => { if (!saving()) void save(() => setAutoTitle(on)); }}
              />
            </div>
            <div class={SETROW_STACK}>
              <div class={NMAIN}>
                <b id="at-model-label">{att("model.label")}</b>
                <span class={NMETA} id="at-model-hint">{att("model.hint")}</span>
              </div>
              <Select
                ref={(el: HTMLSelectElement) => { select = el; }}
                class={WS_SELECT_WIDE}
                name="autoTitleModel"
                data-setting="autoTitleModel"
                aria-labelledby="at-model-label"
                aria-describedby="at-model-hint"
                title={view().autoTitle ? undefined : att("model.off")}
                disabled={!view().autoTitle}
                value={modelKey(view().autoTitleModel)}
                options={modelChoices()}
                onChange={(key) => {
                  const model = modelOfKey(options(), key);
                  if (model !== null) void save(() => setAutoTitleModel(model));
                }}
              />
            </div>
          </div>
        )}
      </Show>
      <Show when={error()}>
        {(m) => <><p class="text-xs text-bad-text" role="alert" id="at-error" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Automatic titles" message={m()} /></>}
      </Show>
    </section>
  );
}
