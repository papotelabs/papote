// `ui-combobox`: a text field with options under it that narrow as the person types. The text is
// free: an option fills the field, it does not limit it. Built on the library's TextField and the
// suggestion popup (Suggestions.tsx, suggestionKeys.ts): ↓ opens the list and moves, ↑ moves, Enter
// chooses the active option (none active: the field's own submit), Escape closes. The caller owns
// the value: `onInput` follows what is typed, `onPick` an option chosen, `onSubmit` Enter.

import { createEffect, createMemo, createSignal, createUniqueId, on, splitProps } from "solid-js";
import { FieldNote, noteAttrs, type Notes } from "./FieldNote";
import { TextField } from "./fields";
import { matchOptions, type ComboChoice } from "./formModel";
import { classes, type Native } from "./native";
import { Suggestions } from "./Suggestions";
import { fieldTakesEscape, suggestionId, suggestionKey } from "./suggestionKeys";

export interface ComboboxProps extends Notes, Omit<Native<HTMLInputElement>, "onInput" | "onKeyDown" | "onFocus" | "onBlur" | "ref"> {
  label: string;
  labelHidden?: boolean;
  value: string;
  options: readonly ComboChoice[];
  placeholder?: string;
  disabled?: boolean;
  maxLength?: number;
  autoFocus?: boolean;
  focusRoot?: () => Element | undefined;
  onInput?: (value: string) => void;
  onPick?: (value: string) => void;
  onSubmit?: (value: string) => void;
  ref?: (el: HTMLInputElement) => void;
}

export function Combobox(props: ComboboxProps) {
  const [own, rest] = splitProps(props, [
    "label", "labelHidden", "value", "options", "placeholder", "disabled", "maxLength", "autoFocus", "focusRoot", "hint", "error", "onInput", "onPick", "onSubmit", "ref", "class",
  ]);
  const id = createUniqueId();
  const listId = `${id}-options`;
  const [input, setInput] = createSignal<HTMLInputElement>();
  const [focused, setFocused] = createSignal(false);
  // Closed by Escape or a choice, until the person types, presses ↓ or presses the field again.
  const [dismissed, setDismissed] = createSignal(false);
  // The list narrows only once the person has typed since it opened: a field holding a choice offers all.
  const [typed, setTyped] = createSignal(false);
  const [active, setActive] = createSignal(-1);
  const items = createMemo(() => (typed() ? matchOptions(own.options, own.value) : [...own.options]));
  const open = () => focused() && !dismissed() && items().length > 0;
  createEffect(on(() => items().map((i) => i.value).join("\n"), () => { setActive(-1); }));
  const reopen = () => { setDismissed(false); setTyped(false); };
  const pick = (index: number) => {
    const item = items()[index];
    if (!item) return;
    setDismissed(true);
    setTyped(false);
    own.onPick?.(item.value);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    if (e.key === "ArrowDown" && !open()) {
      e.preventDefault();
      reopen();
      return;
    }
    const action = suggestionKey(e.key, open() ? items().length : 0, active());
    if (action === null) return;
    e.preventDefault();
    e.stopPropagation();
    if (action.kind === "move") setActive(action.to);
    else if (action.kind === "pick") pick(action.index);
    else setDismissed(true);
  };
  return (
    <div class={classes("ui-combobox flex min-inline-0 flex-col gap-1", own.class)}>
      <TextField
        {...rest}
        ref={(el) => { setInput(el); own.ref?.(el); }}
        label={own.label}
        labelHidden={own.labelHidden}
        placeholder={own.placeholder}
        value={own.value}
        disabled={own.disabled}
        maxLength={own.maxLength}
        autoFocus={own.autoFocus}
        focusRoot={own.focusRoot}
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={open()}
        aria-controls={listId}
        aria-activedescendant={open() && active() >= 0 ? suggestionId(listId, active()) : undefined}
        data-own-escape={fieldTakesEscape({ suggestions: open(), search: false, value: own.value }) ? "true" : undefined}
        {...noteAttrs(`${id}-note`, own)}
        onFocus={() => { setFocused(true); reopen(); }}
        onBlur={() => { setFocused(false); }}
        onPointerDown={() => { if (focused()) reopen(); }}
        onKeyDown={onKeyDown}
        onInput={(v) => { setTyped(true); setDismissed(false); own.onInput?.(v); }}
        onSubmit={(v) => { setDismissed(true); own.onSubmit?.(v); }}
      />
      <FieldNote id={`${id}-note`} hint={own.hint} error={own.error} />
      <Suggestions id={listId} anchor={input()} open={open()} items={items()} active={active()} field={own.label} onPick={pick} onHover={setActive} />
    </div>
  );
}
