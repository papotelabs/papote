// A range slider (Settings › Notifications' volume). Shell-only, like SelectList: the plugin
// contract (packages/plugin/src/components.ts) has no `ui-slider` yet, so a plugin view cannot draw
// one (wiki: UI component guidelines, rule 4, open point). The caller owns the value; `onChange`
// follows the thumb as it moves.

import { splitProps, type JSX } from "solid-js";
import { DISABLED, TOUCH } from "./look";
import { classes, cx, type Native } from "./native";

const SLIDER = cx("ui-slider inline-[12rem] max-inline-full accent-accent", TOUCH, DISABLED);

type InputNative = Native<HTMLInputElement, JSX.InputHTMLAttributes<HTMLInputElement>>;

export interface SliderProps extends Omit<InputNative, "onChange" | "value" | "min" | "max" | "step"> {
  value: number;
  min?: number;
  max?: number;
  step?: number;
  /** Its accessible name: required, a slider has no visible label of its own. */
  label: string;
  disabled?: boolean;
  onChange?: (value: number) => void;
}

export function Slider(props: SliderProps) {
  const [own, rest] = splitProps(props, ["value", "min", "max", "step", "label", "disabled", "onChange", "class"]);
  return (
    <input
      {...rest}
      type="range"
      class={classes(SLIDER, own.class)}
      min={own.min ?? 0}
      max={own.max ?? 100}
      step={own.step ?? 1}
      value={own.value}
      aria-label={own.label}
      disabled={own.disabled ?? false}
      onInput={(e) => {
        const v = Number(e.currentTarget.value);
        if (Number.isFinite(v)) own.onChange?.(v);
      }}
    />
  );
}
