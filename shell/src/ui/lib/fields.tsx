// The library's form controls: `ui-text-field`, `ui-text-area`, `ui-select`, `ui-checkbox`,
// `ui-switch` and `ui-segmented`. A field with a `label` draws it above itself; without one, it
// is labelled where it stands (`aria-labelledby` or `aria-label`, as a settings row does). The
// caller owns the value: a choice calls back at once and the caller sets the prop back.

import { For, Index, Show, createEffect, on, splitProps, type JSX } from "solid-js";
import { rowsOf } from "../../plugins/components";
import { CHOICE_BOX, CHOICE_GRID, DISABLED, FOCUS_INSET, TOUCH } from "./look";
import { classes, cx, type Native } from "./native";
import { autoFocusField } from "./autoFocus";
import { autoGrow } from "./autoGrow";
import { useKeptHeight } from "./keptHeight";
import { inControlRow } from "./controlRow";
import { fieldLabel } from "./fieldLabel";
import { Icon } from "./Icon";
import { lib } from "./libStrings";
import { FIELD_BARE, FIELD_BOX, FIELD_CLIP, FIELD_KEY_HINT } from "./fieldLook";
import { ChoiceText, DONE_LABEL } from "./RadioGroup";

/** A text field's, a text area's and a select's box; 16 px text on a phone, so it does not zoom. */
const FIELD = cx(
  "rounded-sm border border-border-strong bg-surface px-[0.55rem] py-[0.4rem] text-sm font-normal text-text",
  "max-regular:min-inline-0 max-regular:text-[16px]",
  TOUCH,
);

/**
 * A select with its label inline (in a page toolbar's row): the frame holds the muted label, then
 * the bare select, whose value reads as the label's continuation (`Whitespace: All ▾`).
 */
const FIELD_INLINE = cx(
  "ui-field ui-field-inline inline-flex min-inline-0 items-center gap-1 rounded-sm border border-border-strong bg-surface ps-[0.55rem] text-xs whitespace-nowrap text-muted",
  "data-[disabled=true]:opacity-45",
  TOUCH,
);
const SELECT_INLINE = "ui-select ui-select-inline min-inline-0 self-stretch rounded-sm border-0 bg-transparent py-0 ps-0 pe-[0.4rem] text-xs font-normal text-text disabled:cursor-not-allowed max-regular:text-[16px]";

/** The clear button at a filter's end: small, muted, with the icon's own size so the box keeps its height. */
export const CLEAR_BUTTON = cx("inline-flex flex-none cursor-pointer items-center rounded-pill border-0 bg-transparent p-[0.1rem] text-muted hover:text-text", FOCUS_INSET, "[&>.ui-icon]:inline-[0.9rem] [&>.ui-icon]:block-[0.9rem]");

/** The browser's own clear "x" in a `type="search"` input, hidden so the field never shows two. */
const NO_NATIVE_CLEAR = "[&::-webkit-search-cancel-button]:appearance-none";

/** A filter's clear button, for a box drawn by hand: the caller shows it while the field has text and empties the field in `onClear`. */
export function ClearSearchButton(props: { onClear: () => void }) {
  return (
    <button type="button" tabindex="-1" class={CLEAR_BUTTON} aria-label={lib("field.clearSearch")} title={lib("field.clearSearch")} onClick={() => { props.onClear(); }}>
      <Icon name="x" />
    </button>
  );
}

const CHECK_INPUT = "m-0 inline-[1rem] block-[1rem] accent-accent";

const SWITCH = cx(
  "ui-switch group inline-flex items-center gap-2 rounded-sm border-0 bg-transparent p-[0.1rem] text-sm text-inherit",
  DISABLED,
);
/** The track and its knob (`::after`), which slides to the end when on. */
const SWITCH_TRACK = cx(
  "ui-switch-track relative flex-none inline-[2.3rem] block-[1.3rem] rounded-pill bg-border-strong transition-[background] duration-[var(--dur-med)] ease-out",
  "after:absolute after:inset-bs-[3px] after:start-[3px] after:inline-[calc(1.3rem-6px)] after:block-[calc(1.3rem-6px)] after:rounded-[50%] after:bg-white after:content-['']",
  "after:transition-transform after:duration-[var(--dur-med)] after:ease-out",
  "group-aria-checked:bg-accent group-aria-checked:after:bg-on-accent group-aria-checked:after:translate-x-[1rem] rtl:group-aria-checked:after:translate-x-[-1rem]",
  "motion-reduce:transition-none motion-reduce:after:transition-none",
);

const SEGMENTED = "ui-segmented m-0 inline-flex min-inline-0 p-0 flex-wrap inline-fit max-inline-full overflow-hidden rounded-sm border border-border-strong";
const SEGMENT = cx(
  "inline-flex cursor-pointer items-center gap-[0.3rem] border-0 bg-transparent px-[0.7rem] py-1 text-xs text-muted",
  "[&+&]:border-s [&+&]:border-border disabled:cursor-default",
  "aria-pressed:bg-accent aria-pressed:text-on-accent aria-pressed:[&_.prov-dot]:shadow-[0_0_0_1.5px_var(--on-accent)]",
  FOCUS_INSET,
);

/** Wraps a field in its visible label when it has one. */
function Labelled(props: { label: string | undefined; children: JSX.Element }) {
  return (
    <Show when={props.label} fallback={props.children}>
      {(text) => (
        <label class="ui-field flex flex-col gap-[0.2rem] text-xs text-muted">
          <span class="ui-field-label">{text()}</span>
          {props.children}
        </label>
      )}
    </Show>
  );
}

type InputNative = Native<HTMLInputElement, JSX.InputHTMLAttributes<HTMLInputElement>>;

export interface TextFieldProps extends InputNative {
  label?: string;
  /** The label is the field's accessible name only, not drawn above it: the placeholder stands in the field. */
  labelHidden?: boolean;
  placeholder?: string;
  value?: string;
  disabled?: boolean;
  /** What the field takes; `text` when absent. `time` (shell only: Do not disturb's Until) takes `HH:MM`. `password` (shell only: the secret store) is masked. */
  type?: "text" | "number" | "search" | "url" | "time" | "password";
  onInput?: (value: string, e: InputEvent & { currentTarget: HTMLInputElement }) => void;
  /** Enter. */
  onSubmit?: (value: string) => void;
  /** The browser's `change`: the value was committed (Enter, or focus left after an edit). */
  onChange?: JSX.EventHandler<HTMLInputElement, Event>;
  /** A filter: a search icon at the field's start (Escape's emptying is the caller's). */
  search?: boolean;
  /** A filter with text draws a clear button; this runs on its press (none: the input is emptied and `onInput` gets ""). */
  onClear?: () => void;
  /** A key shown at the field's end, a hint only (`Esc`). */
  keyHint?: string;
  /** Focused, its text selected, once shown: at once, or when its dialog opens (autoFocus.ts). */
  autoFocus?: boolean;
  /** A plugin view's field: its view's root, so `autoFocus` follows focusGate.ts. */
  focusRoot?: () => Element | undefined;
}

export function TextField(props: TextFieldProps) {
  const [own, rest] = splitProps(props, ["label", "labelHidden", "placeholder", "value", "disabled", "type", "onInput", "onSubmit", "class", "onKeyDown", "search", "onClear", "keyHint", "autoFocus", "focusRoot", "ref"]);
  const boxed = () => own.search === true || own.keyHint !== undefined;
  let field: HTMLInputElement | undefined;
  // `autoFocus` turned on on a field already drawn (a view's "focus the filter": false, then true):
  // focused as when it was inserted, under the same rule.
  createEffect(on(() => own.autoFocus === true, (now, before) => {
    if (now && before === false && field?.isConnected === true) autoFocusField(field, own.focusRoot);
  }));
  /** The clear button: the caller's `onClear`, else the input emptied through a real `input` event; focus returns to the input. */
  const clear = () => {
    if (own.onClear) own.onClear();
    else if (field) {
      field.value = "";
      field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    }
    field?.focus();
  };
  const input = () => (
    <input
      {...rest}
      ref={(el) => {
        field = el;
        if (own.autoFocus === true) autoFocusField(el, own.focusRoot);
        if (typeof own.ref === "function") own.ref(el);
      }}
      aria-label={fieldLabel(own.label, own.labelHidden).name ?? rest["aria-label"]}
      type={own.type ?? "text"}
      class={cx(NO_NATIVE_CLEAR, boxed() ? FIELD_BARE : classes(cx("ui-text-field", FIELD, FIELD_CLIP), own.class))}
      placeholder={own.placeholder}
      value={own.value ?? ""}
      disabled={own.disabled ?? false}
      onInput={(e) => own.onInput?.(e.currentTarget.value, e)}
      onKeyDown={(e) => {
        if (typeof own.onKeyDown === "function") own.onKeyDown(e);
        if (!e.defaultPrevented && e.key === "Enter" && !e.isComposing) own.onSubmit?.(e.currentTarget.value);
      }}
    />
  );
  return (
    <Labelled label={fieldLabel(own.label, own.labelHidden).above}>
      <Show when={boxed()} fallback={input()}>
        <span class={classes(FIELD_BOX, own.class)} data-disabled={own.disabled === true ? "true" : undefined}>
          <Show when={own.search === true}><Icon name="search" /></Show>
          {input()}
          <Show when={own.search === true && (own.value ?? "") !== "" && own.disabled !== true}>
            <ClearSearchButton onClear={clear} />
          </Show>
          <Show when={own.keyHint}>{(k) => <kbd class={FIELD_KEY_HINT} aria-hidden="true">{k()}</kbd>}</Show>
        </span>
      </Show>
    </Labelled>
  );
}

type AreaNative = Native<HTMLTextAreaElement, JSX.TextareaHTMLAttributes<HTMLTextAreaElement>>;

export interface TextAreaProps extends Omit<AreaNative, "rows"> {
  label?: string;
  placeholder?: string;
  value?: string;
  disabled?: boolean;
  rows?: number;
  onInput?: (value: string, e: InputEvent & { currentTarget: HTMLTextAreaElement }) => void;
  /** The browser's `change`: the value was committed (focus left after an edit). */
  onChange?: JSX.EventHandler<HTMLTextAreaElement, Event>;
  /** Mod+Enter (Ctrl, ⌘ on macOS); Enter alone is a new line. */
  onSubmit?: (value: string) => void;
  /** Grows with its text from its rows up to this share of the window's height, then scrolls (autoGrow.ts); none: fixed rows. Shell only. */
  grow?: number;
  /** The owner's name (useKept.ts): the height the person dragged it to is kept under it (not with `grow`). */
  keep?: string;
}

export function TextArea(props: TextAreaProps) {
  const [own, rest] = splitProps(props, ["label", "placeholder", "value", "disabled", "rows", "onInput", "onSubmit", "class", "onKeyDown", "grow", "keep"]);
  const keptRef = useKeptHeight(() => ("grow" in own ? undefined : own.keep));
  return (
    <Labelled label={own.label}>
      <textarea
        {...rest}
        ref={(el) => {
          if ("grow" in own) autoGrow(el, () => own.grow, () => own.value);
          else keptRef(el);
          if (typeof rest.ref === "function") rest.ref(el);
        }}
        class={classes(cx("ui-text-area resize-y", FIELD), own.class)}
        rows={rowsOf(own.rows)}
        placeholder={own.placeholder}
        value={own.value ?? ""}
        disabled={own.disabled ?? false}
        onInput={(e) => own.onInput?.(e.currentTarget.value, e)}
        onKeyDown={(e) => {
          if (typeof own.onKeyDown === "function") own.onKeyDown(e);
          if (e.defaultPrevented || e.key !== "Enter" || e.isComposing || !(e.ctrlKey || e.metaKey)) return;
          if (!own.onSubmit) return;
          e.preventDefault();
          own.onSubmit(e.currentTarget.value);
        }}
      />
    </Labelled>
  );
}

/** An option the shell draws: a select's or a segmented control's. */
export interface Choice {
  value: string;
  label: string;
  /** Shown as the option's tooltip. */
  detail?: string;
  disabled?: boolean;
  /** A select's option group (`<optgroup>`): consecutive options with the same one share it. */
  group?: string;
}

/** The options in runs of the same group, in order; a run without one stands alone. */
function optionRuns(options: readonly Choice[]): { group: string | undefined; options: Choice[] }[] {
  const runs: { group: string | undefined; options: Choice[] }[] = [];
  for (const o of options) {
    const last = runs.at(-1);
    if (last !== undefined && last.group === o.group) last.options.push(o);
    else runs.push({ group: o.group, options: [o] });
  }
  return runs;
}

type SelectNative = Native<HTMLSelectElement, JSX.SelectHTMLAttributes<HTMLSelectElement>>;

export interface SelectProps extends SelectNative {
  value?: string;
  options: readonly Choice[];
  label?: string;
  /** Shown while the value is none of the options. */
  placeholder?: string;
  disabled?: boolean;
  onChange?: (value: string) => void;
}

export function Select(props: SelectProps) {
  const [own, rest] = splitProps(props, ["value", "options", "label", "placeholder", "disabled", "onChange", "class"]);
  const known = () => own.options.some((o) => o.value === (own.value ?? ""));
  // In a page toolbar's row the label stands inline, in the select's frame; its name stays the label alone.
  const row = inControlRow();
  const inline = () => (row ? own.label : undefined);
  const select = () => (
    <select
      {...rest}
      aria-label={inline() ?? rest["aria-label"]}
      class={classes(inline() === undefined ? cx("ui-select", FIELD) : SELECT_INLINE, own.class)}
      disabled={own.disabled ?? false}
      onChange={(e) => own.onChange?.(e.currentTarget.value)}
    >
      <Show when={!known()}>
        <option value="" disabled selected>{own.placeholder ?? lib("select.choose")}</option>
      </Show>
      <For each={optionRuns(own.options)}>
        {(run) => {
          const option = (o: Choice) => <option value={o.value} title={o.detail} disabled={o.disabled ?? false} selected={o.value === own.value}>{o.label}</option>;
          return (
            <Show when={run.group} fallback={<For each={run.options}>{option}</For>}>
              {(label) => <optgroup label={label()}><For each={run.options}>{option}</For></optgroup>}
            </Show>
          );
        }}
      </For>
    </select>
  );
  return (
    <Show when={inline()} fallback={<Labelled label={own.label}>{select()}</Labelled>}>
      {(label) => (
        <label class={FIELD_INLINE} data-disabled={own.disabled === true ? "true" : undefined}>
          <span class="ui-field-label" aria-hidden="true">{lib("select.inlineLabel", { label: label() })}</span>
          {select()}
        </label>
      )}
    </Show>
  );
}

/**
 * A check box and its label: the box keeps its size, centred on the label's first line; the label
 * wraps, anywhere when one word is too long, so the whole shrinks in a row beside a button.
 */
const CHECK = "ui-check inline-flex min-inline-0 items-start gap-[0.45rem] text-sm";
/** Half of what a `text-sm` line (0.8125rem × the body's 1.5 = 1.21875rem) has over the 1rem box: a
 * fixed length, since WebKit before 16.4 (macOS before 13.3) drops a declaration in `lh`. */
const CHECK_BOX_FIRST_LINE = "flex-none mbs-[0.11rem]";
const CHECK_LABEL = "ui-check-label min-inline-0 [overflow-wrap:anywhere]";
/** With a detail or a badge: the box beside a two-line text, framed like a radio choice. */
const CHECK_FULL = cx("ui-check text-sm", CHOICE_BOX, CHOICE_GRID);

export interface CheckboxProps extends Omit<InputNative, "checked"> {
  checked?: boolean;
  indeterminate?: boolean;
  label: string;
  /** Drawn in place of `label`, showing the same words: a sentence with code spans. */
  labelView?: JSX.Element;
  disabled?: boolean;
  /** A second line under the label. */
  detail?: string;
  /** A short mark after the label (`Recommended`). */
  badge?: string;
  /** Drawn as a choice (framed, its label in the choices' weight) without a detail or a badge too, to line up with those that have one. */
  framed?: boolean;
  /** A done to-do: its label struck through and muted. */
  done?: boolean;
  onChange?: (checked: boolean) => void;
}

export function Checkbox(props: CheckboxProps) {
  const [own, rest] = splitProps(props, ["checked", "indeterminate", "label", "labelView", "disabled", "detail", "badge", "framed", "done", "onChange", "class"]);
  const full = () => own.framed === true || own.detail !== undefined || own.badge !== undefined;
  return (
    <label class={classes(full() ? CHECK_FULL : CHECK, own.class)}>
      <input
        {...rest}
        type="checkbox"
        class={cx(CHECK_INPUT, full() ? "mbs-[0.2rem]" : CHECK_BOX_FIRST_LINE)}
        ref={(el) => { createEffect(() => { el.indeterminate = own.indeterminate ?? false; }); }}
        checked={own.checked ?? false}
        disabled={own.disabled ?? false}
        onChange={(e) => own.onChange?.(e.currentTarget.checked)}
      />
      <Show when={full()} fallback={<span class={cx(CHECK_LABEL, own.done === true && DONE_LABEL)}>{own.labelView ?? own.label}</span>}>
        <ChoiceText option={{ label: own.label, detail: own.detail, badge: own.badge }} done={own.done} />
      </Show>
    </label>
  );
}

type ButtonNative = Native<HTMLButtonElement, JSX.ButtonHTMLAttributes<HTMLButtonElement>>;

export interface SwitchProps extends ButtonNative {
  checked?: boolean;
  /** Its accessible name, and the text beside it unless `labelHidden`. */
  label: string;
  /** The row it stands in already shows what it switches (a settings row). */
  labelHidden?: boolean;
  disabled?: boolean;
  onChange?: (checked: boolean) => void;
}

export function SwitchControl(props: SwitchProps) {
  const [own, rest] = splitProps(props, ["checked", "label", "labelHidden", "disabled", "onChange", "class"]);
  const on = () => own.checked ?? false;
  return (
    <button
      {...rest}
      type="button"
      role="switch"
      class={classes(SWITCH, own.class)}
      aria-checked={on() ? "true" : "false"}
      aria-label={own.labelHidden ? own.label : undefined}
      disabled={own.disabled ?? false}
      onClick={() => own.onChange?.(!on())}
    >
      <span class={SWITCH_TRACK} aria-hidden="true" />
      <Show when={!own.labelHidden}>
        <span class="ui-switch-label">{own.label}</span>
      </Show>
    </button>
  );
}

type GroupNative = Native<HTMLFieldSetElement>;

export interface SegmentedProps extends GroupNative {
  value?: string;
  options: readonly Choice[];
  /** The group's accessible name; or give `aria-labelledby`. */
  label?: string;
  disabled?: boolean;
  onChange?: (value: string) => void;
  /** Drawn before an option's label (a provider's dot). */
  lead?: (option: Choice) => JSX.Element;
}

/** `ui-segmented`: one pressed button among a few, in one bordered row. */
export function Segmented(props: SegmentedProps) {
  const [own, rest] = splitProps(props, ["value", "options", "label", "disabled", "onChange", "lead", "class"]);
  return (
    <fieldset {...rest} class={classes(SEGMENTED, own.class)} aria-label={own.label ?? rest["aria-label"]}>
      {/* By place, not by object: options made anew with the same values (a plan asked again) keep
          their buttons, and the focus on the one pressed. */}
      <Index each={own.options}>
        {(o) => {
          const on = () => o().value === own.value;
          return (
            <button
              type="button"
              class={SEGMENT}
              aria-pressed={on()}
              title={o().detail}
              disabled={(own.disabled ?? false) || (o().disabled ?? false)}
              data-value={o().value}
              onClick={() => { if (!on()) own.onChange?.(o().value); }}
            >
              {own.lead?.(o())}
              {o().label}
            </button>
          );
        }}
      </Index>
    </fieldset>
  );
}
