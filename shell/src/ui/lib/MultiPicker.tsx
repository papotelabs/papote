// `ui-multi-picker`: several choices from a list with a filter. A chip says what is chosen and opens
// a popover holding a filter field and one check box per option (the library's Checkbox). The caller
// owns the chosen values: a change calls back with the whole list, in the options' order. Escape and
// a press outside close the popover (Menu.tsx's Popover). `ui-picker` is the single-choice one.

import { For, Show, createMemo, createSignal, createUniqueId, splitProps } from "solid-js";
import { fill } from "../../state/catalog";
import { Checkbox, TextField } from "./fields";
import { FieldNote, noteAttrs, type Notes } from "./FieldNote";
import { chipText, matchOptions, toggled } from "./formModel";
import { FORM_EN } from "./formStrings";
import { IconButton } from "./Button";
import { Chip } from "./layout";
import { Popover } from "./Menu";
import { classes, type Native } from "./native";
import type { FullChoice } from "./RadioGroup";

export interface MultiPickerProps extends Notes, Native<HTMLDivElement> {
  label: string;
  value: readonly string[];
  options: readonly FullChoice[];
  placeholder?: string;
  filterLabel?: string;
  /** The chip's text for a choice, `{count}` filled in. */
  summary?: string;
  disabled?: boolean;
  width?: number;
  /** An icon button of this Lucide icon opens it, rather than the chip (a narrow head): its name and tooltip say what the chip would. */
  icon?: string;
  onChange?: (values: string[]) => void;
}

export function MultiPicker(props: MultiPickerProps) {
  const [own, rest] = splitProps(props, ["label", "value", "options", "placeholder", "filterLabel", "summary", "disabled", "width", "icon", "hint", "error", "onChange", "class"]);
  const id = createUniqueId();
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLElement>();
  const [query, setQuery] = createSignal("");
  const close = () => { setOpen(false); setQuery(""); };
  const shown = createMemo(() => matchOptions(own.options, query()));
  const chosenLabels = () => own.options.filter((o) => own.value.includes(o.value)).map((o) => o.label);
  const text = () =>
    chipText(chosenLabels(), own.summary, own.placeholder ?? own.label, (count) => fill(FORM_EN.count, { count }));
  const name = () => fill(FORM_EN.named, { label: own.label, value: chosenLabels().length === 0 ? FORM_EN.none : text() });
  const toggle = () => { if (open()) close(); else setOpen(true); };
  return (
    <div {...rest} class={classes("ui-multi-picker flex min-inline-0 flex-col items-start gap-1", own.class)}>
      <Show
        when={own.icon}
        fallback={
          <Chip
            ref={setAnchor}
            caret
            disabled={own.disabled}
            label={text()}
            aria-label={name()}
            {...noteAttrs(`${id}-note`, own)}
            onPress={toggle}
          />
        }
      >
        {(icon) => (
          <IconButton
            ref={setAnchor}
            icon={icon()}
            disabled={own.disabled}
            label={name()}
            {...noteAttrs(`${id}-note`, own)}
            onPress={toggle}
          />
        )}
      </Show>
      <FieldNote id={`${id}-note`} hint={own.hint} error={own.error} />
      <Popover open={open()} anchor={anchor()} label={own.label} width={own.width} compactWidth="fill" placement="bottom-start" onClose={close}>
        <div class="flex flex-col gap-2">
          <TextField
            search
            label={own.filterLabel ?? FORM_EN.filter}
            labelHidden
            placeholder={own.filterLabel ?? FORM_EN.filter}
            value={query()}
            autoFocus
            onInput={(v) => { setQuery(v); }}
          />
          <fieldset aria-label={own.label} class="ui-multi-picker-list m-0 flex min-inline-0 border-0 p-0 max-block-[16rem] flex-col gap-1 overflow-y-auto">
            <For each={shown()}>
              {(o) => (
                <Checkbox
                  label={o.label}
                  detail={o.detail}
                  checked={own.value.includes(o.value)}
                  disabled={o.disabled}
                  data-value={o.value}
                  onChange={() => { own.onChange?.(toggled(own.options, own.value, o.value)); }}
                />
              )}
            </For>
            <Show when={shown().length === 0}>
              <p class="m-0 text-xs text-muted">{FORM_EN.noMatch}</p>
            </Show>
          </fieldset>
        </div>
      </Popover>
    </div>
  );
}
