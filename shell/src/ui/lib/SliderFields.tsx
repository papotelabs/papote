// `ui-slider` and `ui-range-slider`: a track with a reading beside it. The slider is lib/Slider.tsx
// (a native range input); the range puts two of them on one track, each thumb the only part of its
// input that takes the pointer, `low` never past `high`. The caller owns the values: `onInput`
// follows a thumb as it moves, `onChange` comes when it is let go or a key moved it.

import { Show, createUniqueId, splitProps } from "solid-js";
import { fill } from "../../state/catalog";
import { FieldFrame, noteAttrs, type Notes } from "./FieldNote";
import { FORM_EN } from "./formStrings";
import { moveThumb, shareOf, snapTo, type Track } from "./formModel";
import { DISABLED, TOUCH } from "./look";
import { classes, cx, type Native } from "./native";
import { Slider } from "./Slider";

const READING = "ui-slider-reading flex-none min-inline-[3ch] text-end text-xs tabular-nums text-muted";

export interface SliderFieldProps extends Notes, Omit<Native<HTMLDivElement>, "onInput"> {
  label: string;
  value: number;
  track: Track;
  disabled?: boolean;
  /** What the reading shows; the number when absent. */
  valueText?: string;
  onInput?: (value: number) => void;
  onChange?: (value: number) => void;
}

/** A slider with its reading and its note. */
export function SliderField(props: SliderFieldProps) {
  const [own, rest] = splitProps(props, ["label", "value", "track", "disabled", "valueText", "hint", "error", "onInput", "onChange", "class"]);
  const id = createUniqueId();
  return (
    <FieldFrame id={`${id}-note`} label={own.label} labelHidden hint={own.hint} error={own.error}>
      <div
        {...rest}
        class={classes("ui-slider-field flex items-center gap-2", own.class)}
        // The browser's `change` fires when the thumb is let go or a key moved it.
        on:change={(e) => {
          const v = Number((e.target as HTMLInputElement).value);
          if (Number.isFinite(v)) own.onChange?.(snapTo(v, own.track));
        }}
      >
        <Slider
          class="flex-1"
          label={own.label}
          value={own.value}
          min={own.track.min}
          max={own.track.max}
          step={own.track.step}
          disabled={own.disabled}
          {...noteAttrs(`${id}-note`, own)}
          onChange={(v) => { own.onInput?.(snapTo(v, own.track)); }}
        />
        <span class={READING} aria-hidden="true">{own.valueText ?? String(own.value)}</span>
      </div>
    </FieldFrame>
  );
}

/** The two inputs sit on one another: only the thumbs take the pointer. */
const THUMB = cx(
  "ui-range-input pointer-events-none absolute inset-0 m-0 inline-full appearance-none bg-transparent",
  "[&::-webkit-slider-runnable-track]:appearance-none [&::-webkit-slider-runnable-track]:bg-transparent",
  "[&::-webkit-slider-thumb]:pointer-events-auto [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:inline-[1rem] [&::-webkit-slider-thumb]:block-[1rem]",
  "[&::-webkit-slider-thumb]:cursor-pointer [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:border-0 [&::-webkit-slider-thumb]:bg-accent",
  "[&::-moz-range-thumb]:pointer-events-auto [&::-moz-range-thumb]:inline-[1rem] [&::-moz-range-thumb]:block-[1rem]",
  "[&::-moz-range-thumb]:cursor-pointer [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border-0 [&::-moz-range-thumb]:bg-accent",
  "focus-visible:outline-none focus-visible:[&::-webkit-slider-thumb]:outline-2 focus-visible:[&::-webkit-slider-thumb]:outline-offset-2 focus-visible:[&::-webkit-slider-thumb]:outline-accent",
  "disabled:cursor-not-allowed disabled:opacity-45",
);

export interface RangeSliderProps extends Notes, Omit<Native<HTMLFieldSetElement>, "onInput"> {
  label: string;
  low: number;
  high: number;
  track: Track;
  disabled?: boolean;
  valueText?: string;
  lowLabel?: string;
  highLabel?: string;
  onInput?: (range: { low: number; high: number }) => void;
  onChange?: (range: { low: number; high: number }) => void;
}

/** A range slider: two thumbs on one track, with the reading and the note. */
export function RangeSlider(props: RangeSliderProps) {
  const [own, rest] = splitProps(props, ["label", "low", "high", "track", "disabled", "valueText", "lowLabel", "highLabel", "hint", "error", "onInput", "onChange", "class"]);
  const id = createUniqueId();
  const range = () => ({ low: own.low, high: own.high });
  // The thumb's centre is half its width in from the track's ends.
  const at = (v: number) => `calc(0.5rem + (100% - 1rem) * ${String(shareOf(v, own.track))})`;
  const input = (thumb: "low" | "high") => (
    <input
      type="range"
      class={THUMB}
      // The low thumb goes on top once both are near the end, so it can still be grabbed.
      style={{ "z-index": thumb === "low" && shareOf(own.low, own.track) > 0.5 ? 2 : 1 }}
      min={own.track.min}
      max={own.track.max}
      step={own.track.step}
      value={thumb === "low" ? own.low : own.high}
      aria-label={thumb === "low" ? (own.lowLabel ?? fill(FORM_EN.named, { label: own.label, value: FORM_EN.low })) : (own.highLabel ?? fill(FORM_EN.named, { label: own.label, value: FORM_EN.high }))}
      disabled={own.disabled ?? false}
      {...noteAttrs(`${id}-note`, own)}
      onInput={(e) => {
        const v = Number(e.currentTarget.value);
        if (!Number.isFinite(v)) return;
        const next = moveThumb(range(), thumb, v, own.track);
        // The thumb stops at the other: put the input back where the range says.
        e.currentTarget.value = String(thumb === "low" ? next.low : next.high);
        own.onInput?.(next);
      }}
    />
  );
  return (
    <FieldFrame id={`${id}-note`} label={own.label} labelHidden hint={own.hint} error={own.error}>
      <fieldset
        {...rest}
        class={classes(cx("ui-range-slider m-0 flex min-inline-0 items-center gap-2 border-0 p-0", TOUCH, DISABLED), own.class)}
        aria-label={own.label}
        on:change={() => { own.onChange?.(range()); }}
      >
        <div class="relative block-[1.25rem] min-inline-0 flex-1">
          <div class="absolute inset-x-0 inset-bs-[calc(50%-2px)] block-1 rounded-pill bg-border-strong" aria-hidden="true" />
          <div
            class="absolute inset-bs-[calc(50%-2px)] block-1 rounded-pill bg-accent"
            aria-hidden="true"
            style={{ "inset-inline-start": at(own.low), "inline-size": `calc(${at(own.high)} - ${at(own.low)})` }}
          />
          {input("low")}
          {input("high")}
        </div>
        <Show when={own.valueText ?? fill(FORM_EN.range, { low: own.low, high: own.high })}>
          {(t) => <span class={READING} aria-hidden="true">{t()}</span>}
        </Show>
      </fieldset>
    </FieldFrame>
  );
}
