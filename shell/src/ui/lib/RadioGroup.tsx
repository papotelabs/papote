// `ui-radio-group`: one choice among a few, each option drawn in full (its label, a badge, a line
// of detail). Native radios sharing one name, so the browser gives the keys (Tab enters at the
// chosen one, the arrows move the choice). The caller owns the value: a choice calls back at once
// and the caller sets `value` back.

import { Index, Show, createUniqueId, splitProps, type JSX } from "solid-js";
import type { Tone } from "@papote/plugin";
import { Badge } from "./layout";
import { CHOICE, CHOICE_BOX, CHOICE_GRID } from "./look";
import { classes, cx, type Native } from "./native";

/** A choice: its frame, the radio and text, then what the caller adds under it, aligned with the text. */
const RADIO = cx("ui-radio flex flex-col gap-[0.15rem] [&>:not(.ui-radio-main)]:ms-[calc(1rem+var(--space-2))]", CHOICE_BOX);
/** A disabled radio and its text: dimmed, no hand. */
const RADIO_INPUT = "m-0 mbs-[0.2rem] accent-accent disabled:cursor-default disabled:opacity-70 disabled:[&+.ui-choice-text]:cursor-default disabled:[&+.ui-choice-text]:opacity-70";

/** An option the shell draws in full: a radio's, a list box's. */
export interface FullChoice {
  value: string;
  label: string;
  /** A second line under the label. */
  detail?: string;
  /** A short mark after the label (`default`, `Recommended`). */
  badge?: string;
  badgeTone?: Tone;
  /** A Lucide name before the label (a list box's items). */
  icon?: string;
  disabled?: boolean;
  /** A list box's: plain muted text at the row's end (`↑3 ↓1`). */
  trailing?: string;
  /** A list box's: the key of the group heading it is listed under. */
  group?: string;
  /** A list box's: a toggle button at the row's end (a star), drawn when the list box has `onOptionToggle`. */
  toggle?: { label: string; pressed: boolean; icon: string } | undefined;
}

export interface RadioGroupProps extends Native<HTMLDivElement> {
  value?: string;
  options: readonly FullChoice[];
  /** The group's accessible name; or give `aria-labelledby`. */
  label?: string;
  disabled?: boolean;
  onChange?: (value: string) => void;
  /**
   * Drawn after an option, outside its label (the shell's own: the Question card's "Other" field).
   * Not in the plugin contract.
   */
  after?: (option: FullChoice) => JSX.Element;
  /** The id of what describes an option's radio (the Question card's preview); none when absent. Not in the plugin contract. */
  describedBy?: (option: FullChoice) => string | undefined;
}

export function RadioGroup(props: RadioGroupProps) {
  const [own, rest] = splitProps(props, ["value", "options", "label", "disabled", "onChange", "after", "describedBy", "class"]);
  const name = createUniqueId();
  return (
    <div {...rest} class={classes("ui-radio-group flex flex-col gap-[2px] text-sm", own.class)} role="radiogroup" aria-label={own.label ?? rest["aria-label"]}>
      <Index each={own.options}>
        {(o) => (
          <div class={RADIO} data-value={o().value}>
            <label class={cx("ui-radio-main", CHOICE_GRID)}>
              <input
                type="radio"
                class={RADIO_INPUT}
                name={name}
                value={o().value}
                checked={o().value === own.value}
                aria-describedby={own.describedBy?.(o())}
                disabled={(own.disabled ?? false) || (o().disabled ?? false)}
                onChange={() => own.onChange?.(o().value)}
              />
              <ChoiceText option={o()} />
            </label>
            {own.after?.(o())}
          </div>
        )}
      </Index>
    </div>
  );
}

/** A done to-do's label: struck through, in the muted text colour (readable, as every muted text). */
export const DONE_LABEL = "ui-done text-muted line-through";

/** An option's label, badge and detail, as a radio, a checkbox and a list box item draw them. `done`: its label struck through. */
export function ChoiceText(props: { option: Pick<FullChoice, "label" | "detail" | "badge" | "badgeTone">; done?: boolean }) {
  return (
    <span class={CHOICE.text}>
      <span class={CHOICE.label}>
        <Show when={props.done === true} fallback={props.option.label}><span class={DONE_LABEL}>{props.option.label}</span></Show>
        <Show when={props.option.badge}>{(b) => <>{" "}<Badge tone={props.option.badgeTone}>{b()}</Badge></>}</Show>
      </span>
      <Show when={props.option.detail}>{(d) => <span class={CHOICE.detail}>{d()}</span>}</Show>
    </span>
  );
}
