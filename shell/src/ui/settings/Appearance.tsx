// Settings › Appearance (`/settings/appearance`): the colour theme, System, Light or Dark (MVP row
// 117, proposed), and Motion's Animate panels (on by default: panels slide and fade as they collapse
// and open, state/motion.ts). Kept on this computer, in the webview's storage, not in the backend:
// each machine keeps its own, for every workspace. A choice draws at once; there is no Save.

import { Show, createSignal } from "solid-js";
import { animatePanels, setAnimatePanels } from "../../state/motion";
import { THEME_CHOICES, parseThemeChoice, setThemeChoice, themeChoice, themeMode, type ThemeChoice } from "../../state/theme";
import { type Choice, Glyph, Select, SwitchControl } from "../lib";
import { BADGE_NON, CARD, NOTE_LINE, PAGE_HEAD, PAGE_TITLE, SETROW, SETTINGS_MAIN } from "./look";
import { NMAIN, NMETA } from "../look";
import { gs } from "./generalStrings";

const OPTIONS: Choice[] = THEME_CHOICES.map((c: ThemeChoice) => ({ value: c, label: gs(`look.theme.${c}`) }));

// Takes no snapshot: the theme is the same in every workspace (Settings passes one; it is unused).
export function Appearance() {
  const [unsaved, setUnsaved] = createSignal(false);
  const choose = (value: string) => setUnsaved(!setThemeChoice(parseThemeChoice(value)));

  return (
    <div class={SETTINGS_MAIN} data-settings-page="appearance">
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>{gs("look.title")}</h1>
          <span class={BADGE_NON} title={gs("look.scopeTitle")}>{gs("look.scope")}</span>
        </div>
        <p>{gs("look.intro")}</p>
      </div>

      <section class={CARD} id="appearance-theme" aria-labelledby="theme-h">
        <h2 id="theme-h">{gs("look.colours")}</h2>
        <div>
          <div class={SETROW}>
            <div class={NMAIN}>
              <b id="theme-label">{gs("look.theme")}</b>
              <span class={NMETA} id="theme-hint">
                <Show when={themeChoice() === "system"} fallback={gs("look.theme.fixed")}>
                  {gs("look.theme.follows", { mode: themeMode() })}
                </Show>
              </span>
            </div>
            <Select
              name="theme"
              data-setting="theme"
              aria-labelledby="theme-label"
              aria-describedby="theme-hint"
              value={themeChoice()}
              options={OPTIONS}
              onChange={choose}
            />
          </div>
        </div>
        <Show when={unsaved()}>
          <p class="text-xs text-bad-text" role="alert" data-save-error="">
            {gs("look.refused")}
          </p>
        </Show>
        <div class={NOTE_LINE}>
          <Glyph name="lock" />
          <span>{gs("look.kept")}</span>
        </div>
      </section>

      <MotionCard />
    </div>
  );
}

/** Animate panels: whether panels slide and fade as they collapse and open, on by default. */
function MotionCard() {
  const [unsaved, setUnsaved] = createSignal(false);
  return (
    <section class={CARD} id="appearance-motion" aria-labelledby="motion-h">
      <h2 id="motion-h">{gs("look.motion")}</h2>
      <div>
        <div class={SETROW}>
          <div class={NMAIN}>
            <b id="animate-panels-label">{gs("look.animate")}</b>
            <span class={NMETA} id="animate-panels-hint">
              {gs("look.animate.hint")}
            </span>
          </div>
          <SwitchControl
            labelHidden
            label={gs("look.animate")}
            data-setting="animate-panels"
            aria-describedby="animate-panels-hint"
            checked={animatePanels()}
            onChange={(on) => setUnsaved(!setAnimatePanels(on))}
          />
        </div>
      </div>
      <Show when={unsaved()}>
        <p class="text-xs text-bad-text" role="alert" data-save-error="animate-panels">
          This computer refused to keep the choice: it holds until Papote closes.
        </p>
      </Show>
    </section>
  );
}
