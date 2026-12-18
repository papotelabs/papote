// Settings › General › Automations (wiki: Automated notes › Limits): how many automated runs go on
// at once across Papote (`automationConcurrency`, 1 to 8) and how many runs are kept of each
// automation (`automationRunsKept`, 1 to 50). Instance-wide and not tied to the Updates flag, as
// Auto title. A number is saved when its field is left or Enter is pressed (`general.set`, its own
// field alone); one out of range is said under the field and the saved one stays in force; a
// refusal of the server's is said under the rows, each setting's apart. A number chosen while a
// save is pending shows at once and is sent after it. No mockup draws this card.

import { For, Show, createSignal, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { createStore } from "solid-js/store";
import { AUTOMATION_CONCURRENCY, AUTOMATION_RUNS_KEPT, type CountRange } from "../../api/generalWire";
import { messageOf } from "../../state/client";
import { countToSave, generalLoad, generalView, loadGeneral, setAutomationConcurrency, setAutomationRunsKept, startGeneral } from "../../state/generalSettings";
import { Button, TextField } from "../lib";
import { NMAIN, NMETA } from "../look";
import { CARD, SETROW_STACK, WS_ACTIONS, WS_FIELD, WS_FIELD_ERROR, WS_UNIT } from "./look";
import { alt } from "./automationLimitsStrings";

type Setting = "automationConcurrency" | "automationRunsKept";
const SETTINGS: readonly Setting[] = ["automationConcurrency", "automationRunsKept"];

/** One count: its words, its field with the unit, and under it why what was typed is not saved. */
function CountRow(props: {
  /** The setting's name on the wire: the field's `name` and `data-setting`, and the stem of its ids. */
  setting: Setting;
  label: string;
  hint: string;
  range: CountRange;
  /** The number saved. */
  value: number;
  /** The number last chosen while its save is pending; null when none is. */
  pending: number | null;
  onSave: (value: number) => void;
}) {
  /** What the person typed, until it is committed; null shows the number chosen or saved. */
  const [typed, setTyped] = createSignal<string | null>(null);
  const [invalid, setInvalid] = createSignal(false);
  const id = (part: string) => `${props.setting}-${part}`;
  const commit = (text: string) => {
    const n = countToSave(text, props.range);
    setInvalid(n === null);
    if (n === null) return;
    setTyped(null);
    // Against the last choice: one made while a save is pending is sent after it, even back to the saved number.
    if (n !== (props.pending ?? props.value)) props.onSave(n);
  };
  return (
    <div class={SETROW_STACK}>
      <div class={NMAIN}>
        <b id={id("label")}>{props.label}</b>
        <span class={NMETA} id={id("hint")}>{props.hint}</span>
      </div>
      <div class={WS_FIELD}>
        <label class={WS_UNIT}>
          <TextField
            class="font-mono"
            inputmode="numeric"
            name={props.setting}
            data-setting={props.setting}
            aria-labelledby={id("label")}
            aria-describedby={invalid() ? `${id("hint")} ${id("error")}` : id("hint")}
            aria-invalid={invalid() ? "true" : undefined}
            value={typed() ?? String(props.pending ?? props.value)}
            onInput={(v) => { setTyped(v); }}
            onChange={(e) => { commit(e.currentTarget.value); }}
            onSubmit={commit}
          />
          {alt("unit")}
        </label>
        <Show when={invalid()}>
          <p class={WS_FIELD_ERROR} id={id("error")}>{alt("invalid", { min: props.range.min, max: props.range.max, current: props.value })}</p>
        </Show>
      </div>
    </div>
  );
}

export function AutomationLimits() {
  /** Per setting: the server's refusal of its last save, kept until a save of it succeeds. */
  const [errors, setErrors] = createStore<Record<Setting, string | null>>({ automationConcurrency: null, automationRunsKept: null });
  /** Per setting: the number its pending save sends, shown in its field meanwhile. */
  const [pending, setPending] = createStore<Record<Setting, number | null>>({ automationConcurrency: null, automationRunsKept: null });
  /** Per setting, counts the saves made: only the last one's outcome is said. The store sends them in order. */
  const made: Record<Setting, number> = { automationConcurrency: 0, automationRunsKept: 0 };

  const loadError = () => {
    const l = generalLoad();
    return l.status === "error" ? l.message : null;
  };

  onMount(startGeneral);

  const save = async (setting: Setting, n: number) => {
    const mine = ++made[setting];
    setPending(setting, n);
    let failed: string | null = null;
    try {
      await (setting === "automationConcurrency" ? setAutomationConcurrency(n) : setAutomationRunsKept(n));
    } catch (e: unknown) {
      failed = messageOf(e);
    }
    if (mine !== made[setting]) return;
    setPending(setting, null);
    setErrors(setting, failed);
  };
  const saving = () => SETTINGS.some((s) => pending[s] !== null);

  return (
    <section class={CARD} id="automations" aria-labelledby="al-h" aria-busy={saving()} data-settings-card="automations">
      <div>
        <h2 id="al-h">{alt("title")}</h2>
        <p class={NMETA}>{alt("intro")}</p>
      </div>
      <Show when={generalLoad().status === "loading"}>
        <output class={`${NMETA} block`}>{alt("loading")}</output>
      </Show>
      <Show when={loadError()}>
        {(message) => (
          <div class={WS_ACTIONS}>
            <p class="text-xs text-bad-text" role="alert">{alt("loadFailed", { message: message() })}</p>
            <InvestigateError surface="settings" area="Automation limits" message={alt("loadFailed", { message: message() })} />
            <Button size="large" data-action="retry-automations" onPress={() => void loadGeneral()}>{alt("retry")}</Button>
          </div>
        )}
      </Show>
      <Show when={generalView()}>
        {(view) => (
          <div>
            <CountRow
              setting="automationConcurrency"
              label={alt("concurrency.label")}
              hint={alt("concurrency.hint", { ...AUTOMATION_CONCURRENCY })}
              range={AUTOMATION_CONCURRENCY}
              value={view().automationConcurrency}
              pending={pending.automationConcurrency}
              onSave={(n) => void save("automationConcurrency", n)}
            />
            <CountRow
              setting="automationRunsKept"
              label={alt("kept.label")}
              hint={alt("kept.hint", { ...AUTOMATION_RUNS_KEPT })}
              range={AUTOMATION_RUNS_KEPT}
              value={view().automationRunsKept}
              pending={pending.automationRunsKept}
              onSave={(n) => void save("automationRunsKept", n)}
            />
          </div>
        )}
      </Show>
      <For each={SETTINGS}>
        {(setting) => (
          <Show when={errors[setting]}>
            {(m) => <><p class="text-xs text-bad-text" role="alert" id={`al-error-${setting}`} data-save-error={setting}>{m()}</p><InvestigateError surface="settings" area="Automation limits" message={m()} details={{ Setting: setting }} /></>}
          </Show>
        )}
      </For>
    </section>
  );
}
