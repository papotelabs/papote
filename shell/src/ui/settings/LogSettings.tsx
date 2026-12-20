// Settings › General › Logs (wiki: Log widget, "Settings: the cap is the person's"; mockup
// generic/log-settings.html): the lines and the memory each log keeps. App-wide and this
// computer's (state/logPrefs.ts); a change applies at once to the logs held. A number out of range
// is said under the field and the last valid one stays in force.

import { LOG_LINES, LOG_MIB } from "@papote/plugin";
import { createSignal, Show } from "solid-js";
import { currentLocale } from "../../state/locale";
import { LOG_MIB_CHOICES, linesOf, logPrefs, setLogPrefs, type LogPrefs } from "../../state/logPrefs";
import { Select, TextField } from "../lib";
import { NMAIN, NMETA } from "../look";
import { CARD, SETROW_STACK, WS_FIELD, WS_FIELD_ERROR, WS_UNIT } from "./look";
import { lt } from "./logSettingsStrings";

export function LogSettings() {
  const locale = () => currentLocale();
  const num = (n: number) => new Intl.NumberFormat(locale()).format(n);
  /** What the person typed in the lines field, until it is committed; null shows the setting. */
  const [typed, setTyped] = createSignal<string | null>(null);
  const [invalid, setInvalid] = createSignal(false);
  const [note, setNote] = createSignal<string | null>(null);

  const save = (next: LogPrefs) => {
    const before = logPrefs();
    if (next.maxLines === before.maxLines && next.maxMib === before.maxMib) return;
    const lowered = next.maxLines < before.maxLines || next.maxMib < before.maxMib;
    const saved = setLogPrefs(next);
    if (!saved) setNote(lt("unsaved"));
    else setNote(lt(lowered ? "lowered" : "raised"));
  };
  const commitLines = (value: string) => {
    const n = linesOf(value);
    if (n === null) {
      setInvalid(true);
      return;
    }
    setInvalid(false);
    setTyped(null);
    save({ ...logPrefs(), maxLines: n });
  };
  const memoryChoices = () => LOG_MIB_CHOICES.map((n) => ({ value: String(n), label: lt(n === LOG_MIB.default ? "memory.default" : "memory.option", { n }) }));

  return (
    <section class={CARD} id="logs" aria-labelledby="logs-h" data-settings-card="logs">
      <div>
        <h2 id="logs-h">{lt("title")}</h2>
        <p class={NMETA}>{lt("intro")}</p>
      </div>
      <div>
        <div class={SETROW_STACK}>
          <div class={NMAIN}>
            <b id="log-lines-label">{lt("lines.label")}</b>
            <span class={NMETA} id="log-lines-hint">{lt("lines.hint", { min: LOG_LINES.min, max: LOG_LINES.max })}</span>
          </div>
          <div class={WS_FIELD}>
            <label class={WS_UNIT}>
              <TextField
                class="font-mono"
                inputmode="numeric"
                name="logMaxLines"
                data-setting="logMaxLines"
                aria-labelledby="log-lines-label"
                aria-describedby={invalid() ? "log-lines-hint log-lines-error" : "log-lines-hint"}
                aria-invalid={invalid() ? "true" : undefined}
                value={typed() ?? num(logPrefs().maxLines)}
                onInput={(v) => { setTyped(v); }}
                onChange={(e) => { commitLines(e.currentTarget.value); }}
                onSubmit={commitLines}
              />
              {lt("lines.unit")}
            </label>
            <Show when={invalid()}>
              <p class={WS_FIELD_ERROR} id="log-lines-error">
                {lt("lines.invalid", { min: LOG_LINES.min, max: LOG_LINES.max, current: logPrefs().maxLines })}
              </p>
            </Show>
          </div>
        </div>
        <div class={SETROW_STACK}>
          <div class={NMAIN}>
            <b id="log-memory-label">{lt("memory.label")}</b>
            <span class={NMETA} id="log-memory-hint">{lt("memory.hint", { min: LOG_MIB.min, max: LOG_MIB.max })}</span>
          </div>
          <div class={WS_FIELD}>
            {/* Not in WS_UNIT, a number field's width: the select is as wide as its longest option. */}
            <Select
              class="max-inline-full"
              name="logMaxMib"
              data-setting="logMaxMib"
              aria-labelledby="log-memory-label"
              aria-describedby="log-memory-hint"
              value={String(logPrefs().maxMib)}
              options={memoryChoices()}
              onChange={(v) => { save({ ...logPrefs(), maxMib: Number(v) }); }}
            />
          </div>
        </div>
      </div>
      <Show when={note()}>{(n) => <output class={`block ${NMETA}`}>{n()}</output>}</Show>
    </section>
  );
}
