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

const LABELS: Record<ThemeChoice, string> = { system: "System", light: "Light", dark: "Dark" };
const OPTIONS: Choice[] = THEME_CHOICES.map((c) => ({ value: c, label: c === "system" ? `${LABELS[c]} (default)` : LABELS[c] }));

// Takes no snapshot: the theme is the same in every workspace (Settings passes one; it is unused).
export function Appearance() {
  const [unsaved, setUnsaved] = createSignal(false);
  const choose = (value: string) => setUnsaved(!setThemeChoice(parseThemeChoice(value)));

  return (
    <div class={SETTINGS_MAIN} data-settings-page="appearance">
      <div class={PAGE_HEAD}>
        <div class={PAGE_TITLE}>
          <h1>Appearance</h1>
          <span class={BADGE_NON} title="Applies to this computer, every workspace">this computer</span>
        </div>
        <p>How Papote looks on this computer.</p>
      </div>

      <section class={CARD} id="appearance-theme" aria-labelledby="theme-h">
        <h2 id="theme-h">Colours</h2>
        <div>
          <div class={SETROW}>
            <div class={NMAIN}>
              <b id="theme-label">Theme</b>
              <span class={NMETA} id="theme-hint">
                <Show when={themeChoice() === "system"} fallback="The same whatever your system uses.">
                  Follows your system's light or dark mode: {themeMode()} now.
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
            This computer refused to keep the choice: it holds until Papote closes.
          </p>
        </Show>
        <div class={NOTE_LINE}>
          <Glyph name="lock" />
          <span>Kept on this computer, not in the workspace's files: each computer keeps its own.</span>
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
      <h2 id="motion-h">Motion</h2>
      <div>
        <div class={SETROW}>
          <div class={NMAIN}>
            <b id="animate-panels-label">Animate panels</b>
            <span class={NMETA} id="animate-panels-hint">
              Panels such as the conversations slide and fade as they collapse and open. Off, they do it at once. With
              your system's reduce motion on, they only fade.
            </span>
          </div>
          <SwitchControl
            labelHidden
            label="Animate panels"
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
