// The bridge of the forms family: `ui-slider`, `ui-range-slider`, `ui-number-field`, `ui-combobox`,
// `ui-multi-picker`, `ui-tag-input`, `ui-kv-editor`, `ui-date-field`, `ui-time-field` and
// `ui-icon-picker` read their node's props into the library (ui/lib). What the person does is shown at once (the shell writes the prop in
// the tree) and then sent: `change` for a committed value, `input` for a slider's moving thumb (at
// most every 100 ms, and only when the view listens) and for a combobox's typing (with a seq, as a
// text field's). A view that sets the prop back wins.

import { onCleanup } from "solid-js";
import { FORM_MAX_ITEMS } from "@papote/plugin";
import { choiceOptionsOf, maxLengthOf, textOf } from "../../plugins/components";
import { Combobox as LibCombobox } from "../lib/Combobox";
import { DateTimeField as LibDateTimeField, type DateTimeKind } from "../lib/DateTimeField";
import { IconPicker as LibIconPicker } from "../lib/IconPicker";
import { KvEditor as LibKvEditor } from "../lib/KvEditor";
import { MultiPicker as LibMultiPicker } from "../lib/MultiPicker";
import { NumberField as LibNumberField } from "../lib/NumberField";
import { RangeSlider as LibRangeSlider, SliderField } from "../lib/SliderFields";
import { TagInput as LibTagInput } from "../lib/TagInput";
import {
  boundsOf, comboOptionsOf, iconLabelsOf, iconListOf, kvEntriesOf, maxTagsOf, notesOf, rangeOf, snapTo, textListOf, trackOf,
} from "../lib/formModel";
import { pickerWidthOf } from "../lib/nav/navModel";
import type { ViewRuntime } from "../../plugins/runtime";
import { bind, flag, keepOf, type Part } from "./remoteCtx";

type PartProps = Parameters<Part>[0];

interface InputThrottle {
  /** Sends `input` now, or once `ms` have passed since the last one if no later one comes first. */
  send: (rt: ViewRuntime, id: string, payload: Record<string, unknown>) => void;
  /** Drops the `input` waiting, if any: a `change` sent must not be followed by a late `input`. */
  cancel: () => void;
}

/** A slider's `input` at most every `ms`: the first at once, then the latest of those that came meanwhile. */
export function inputThrottle(ms: number): InputThrottle {
  let last = Number.NEGATIVE_INFINITY;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: (() => void) | undefined;
  const cancel = () => {
    clearTimeout(timer);
    timer = undefined;
    pending = undefined;
  };
  onCleanup(cancel);
  return {
    cancel,
    send: (rt, id, payload) => {
      const job = () => { rt.event(id, "input", payload); };
      const wait = last + ms - Date.now();
      if (wait <= 0) {
        last = Date.now();
        pending = undefined;
        job();
        return;
      }
      pending = job;
      timer ??= setTimeout(() => {
        timer = undefined;
        last = Date.now();
        const p = pending;
        pending = undefined;
        p?.();
      }, wait);
    },
  };
}

/** Shows `value` in the tree at once, then tells the view. */
function commit(part: PartProps, name: string, prop: string, value: unknown, payload: Record<string, unknown>): void {
  part.ctx.rt.tree.local(part.node.id, prop, value);
  part.ctx.rt.event(part.node.id, name, payload);
}

const notes = (part: PartProps) => notesOf(part.node.props);
const label = (part: PartProps, fallback: string) => textOf(part.node.props.label) || fallback;

export const Slider: Part = (props) => {
  const track = () => trackOf(props.node.props);
  const live = inputThrottle(100);
  return (
    <SliderField
      ref={(el: HTMLElement) => { bind(el, props.node.id, props.ctx); }}
      label={label(props, "Value")}
      value={snapTo(props.node.props.value, track())}
      track={track()}
      disabled={flag(props.node.props.disabled)}
      valueText={textOf(props.node.props.valueText) || undefined}
      hint={notes(props).hint}
      error={notes(props).error}
      data-node={props.node.id}
      onInput={(value) => {
        props.ctx.rt.tree.local(props.node.id, "value", value);
        live.send(props.ctx.rt, props.node.id, { value });
      }}
      onChange={(value) => {
        live.cancel();
        commit(props, "change", "value", value, { value });
      }}
    />
  );
};

export const RangeSlider: Part = (props) => {
  const track = () => trackOf(props.node.props);
  const range = () => rangeOf(props.node.props.low, props.node.props.high, track());
  const live = inputThrottle(100);
  return (
    <LibRangeSlider
      ref={(el: HTMLElement) => { bind(el, props.node.id, props.ctx); }}
      label={label(props, "Range")}
      low={range().low}
      high={range().high}
      track={track()}
      disabled={flag(props.node.props.disabled)}
      valueText={textOf(props.node.props.valueText) || undefined}
      lowLabel={textOf(props.node.props.lowLabel) || undefined}
      highLabel={textOf(props.node.props.highLabel) || undefined}
      hint={notes(props).hint}
      error={notes(props).error}
      data-node={props.node.id}
      onInput={(r) => {
        props.ctx.rt.tree.local(props.node.id, "low", r.low);
        props.ctx.rt.tree.local(props.node.id, "high", r.high);
        live.send(props.ctx.rt, props.node.id, r);
      }}
      onChange={(r) => {
        live.cancel();
        props.ctx.rt.event(props.node.id, "change", r);
      }}
    />
  );
};

export const NumberField: Part = (props) => {
  const bounds = () => boundsOf(props.node.props);
  const value = () => {
    const v = props.node.props.value;
    return typeof v === "number" && Number.isFinite(v) ? v : null;
  };
  return (
    <LibNumberField
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      label={label(props, "Number")}
      labelHidden={flag(props.node.props.labelHidden)}
      value={value()}
      min={bounds().min}
      max={bounds().max}
      step={bounds().step}
      placeholder={textOf(props.node.props.placeholder) || undefined}
      unit={textOf(props.node.props.unit) || undefined}
      disabled={flag(props.node.props.disabled)}
      focusRoot={() => props.ctx.root()}
      hint={notes(props).hint}
      error={notes(props).error}
      keep={keepOf(props.node)}
      data-node={props.node.id}
      onChange={(v) => { commit(props, "change", "value", v, { value: v }); }}
    />
  );
};

export const Combobox: Part = (props) => {
  const id = () => props.node.id;
  return (
    <LibCombobox
      ref={(el) => { bind(el, id(), props.ctx); }}
      label={label(props, "Text")}
      labelHidden={flag(props.node.props.labelHidden)}
      value={textOf(props.node.props.value)}
      options={comboOptionsOf(props.node.props.options)}
      placeholder={textOf(props.node.props.placeholder) || undefined}
      disabled={flag(props.node.props.disabled)}
      maxLength={maxLengthOf(props.node.props.maxLength)}
      autoFocus={flag(props.node.props.autoFocus)}
      focusRoot={() => props.ctx.root()}
      hint={notes(props).hint}
      error={notes(props).error}
      data-node={id()}
      onInput={(value) => { props.ctx.rt.input(id(), value); }}
      // The field holds the option at once: the view hears the input (with its seq), then the choice.
      onPick={(value) => {
        props.ctx.rt.input(id(), value);
        props.ctx.rt.event(id(), "change", { value });
      }}
      onSubmit={(value) => { props.ctx.rt.event(id(), "submit", { value }); }}
    />
  );
};

export const MultiPicker: Part = (props) => (
  <LibMultiPicker
    ref={(el: HTMLElement) => { bind(el, props.node.id, props.ctx); }}
    label={label(props, "Choices")}
    value={textListOf(props.node.props.value)}
    options={choiceOptionsOf(props.node.props.options)}
    placeholder={textOf(props.node.props.placeholder) || undefined}
    filterLabel={textOf(props.node.props.filterLabel) || undefined}
    summary={textOf(props.node.props.summary) || undefined}
    disabled={flag(props.node.props.disabled)}
    width={pickerWidthOf(props.node.props.width)}
    hint={notes(props).hint}
    error={notes(props).error}
    data-node={props.node.id}
    onChange={(values) => { commit(props, "change", "value", values, { values }); }}
  />
);

export const TagInput: Part = (props) => (
  <LibTagInput
    ref={(el: HTMLElement) => { bind(el, props.node.id, props.ctx); }}
    label={label(props, "Tags")}
    value={textListOf(props.node.props.value)}
    placeholder={textOf(props.node.props.placeholder) || undefined}
    removeLabel={textOf(props.node.props.removeLabel) || undefined}
    maxTags={maxTagsOf(props.node.props.maxTags)}
    maxLength={maxLengthOf(props.node.props.maxLength)}
    disabled={flag(props.node.props.disabled)}
    hint={notes(props).hint}
    error={notes(props).error}
    keep={keepOf(props.node)}
    data-node={props.node.id}
    onChange={(values) => { commit(props, "change", "value", values, { values }); }}
  />
);

export const KvEditor: Part = (props) => (
  <LibKvEditor
    ref={(el: HTMLElement) => { bind(el, props.node.id, props.ctx); }}
    label={label(props, "Values")}
    entries={kvEntriesOf(props.node.props.entries)}
    nameLabel={textOf(props.node.props.nameLabel) || undefined}
    valueLabel={textOf(props.node.props.valueLabel) || undefined}
    addLabel={textOf(props.node.props.addLabel) || undefined}
    removeLabel={textOf(props.node.props.removeLabel) || undefined}
    removeUnnamedLabel={textOf(props.node.props.removeUnnamedLabel) || undefined}
    disabled={flag(props.node.props.disabled)}
    max={FORM_MAX_ITEMS}
    hint={notes(props).hint}
    error={notes(props).error}
    data-node={props.node.id}
    onChange={(entries) => { commit(props, "change", "entries", entries, { entries }); }}
  />
);

/** `ui-date-field` and `ui-time-field`: the value is shown at once, then `change` with it (`""` when emptied). */
const dateTimePart = (kind: DateTimeKind): Part => (props) => (
  <LibDateTimeField
    ref={(el) => { bind(el, props.node.id, props.ctx); }}
    kind={kind}
    label={label(props, kind === "date" ? "Date" : "Time")}
    labelHidden={flag(props.node.props.labelHidden)}
    value={textOf(props.node.props.value)}
    min={textOf(props.node.props.min) || undefined}
    max={textOf(props.node.props.max) || undefined}
    disabled={flag(props.node.props.disabled)}
    hint={notes(props).hint}
    error={notes(props).error}
    data-node={props.node.id}
    onChange={(value) => { commit(props, "change", "value", value, { value }); }}
  />
);

export const DateField: Part = dateTimePart("date");
export const TimeField: Part = dateTimePart("time");

export const IconPicker: Part = (props) => {
  const value = () => textOf(props.node.props.value);
  return (
    <LibIconPicker
      ref={(el: HTMLElement) => { bind(el, props.node.id, props.ctx); }}
      label={label(props, "Icon")}
      value={value()}
      icons={iconListOf(props.node.props.icons)}
      labels={iconLabelsOf(props.node.props.labels)}
      disabled={flag(props.node.props.disabled)}
      hint={notes(props).hint}
      error={notes(props).error}
      data-node={props.node.id}
      onChange={(name) => { commit(props, "change", "value", name, { value: name }); }}
    />
  );
};
