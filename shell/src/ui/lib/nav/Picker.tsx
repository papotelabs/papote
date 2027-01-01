// `ui-picker`: a chip that opens a popover holding a list box (and a filter field when there are
// many options). The chip shows the chosen option's label. Choosing closes the popover and calls
// `onChange`; the caller owns `value`. Escape and a press outside close it (Menu.tsx's Popover).
// A filter that matches no option says so under the field, as `ui-multi-picker` does. In the
// filter, ArrowDown moves to the list and Enter picks the first match (or the chosen one, shown).
// `ui-tabs` with `collapse` draws its tabs through this when the view is narrow.

import { Show, createMemo, createSignal, splitProps } from "solid-js";
import type { ListboxGroup, Tone } from "@papote/plugin";
import { Listbox } from "../Listbox";
import { Chip } from "../layout";
import { Popover } from "../Menu";
import { classes, type Native } from "../native";
import type { FullChoice } from "../RadioGroup";
import { TextField } from "../fields";
import { FORM_EN } from "../formStrings";
import { filterOptions } from "./navModel";
import { navWords } from "./navStrings";

export interface PickerProps extends Native<HTMLDivElement> {
  value?: string;
  options: readonly FullChoice[];
  /** The chip's and the list's accessible name. */
  label: string;
  icon?: string;
  /** Shown on the chip while the value is none of the options. */
  placeholder?: string;
  tone?: Tone;
  disabled?: boolean;
  mono?: boolean;
  dashed?: boolean;
  check?: "start" | "end";
  groups?: readonly ListboxGroup[];
  /** A filter field above the list. */
  filter?: boolean;
  filterLabel?: string;
  /** The popover's width in rem. */
  width?: number;
  onChange?: (value: string) => void;
}

export function Picker(props: PickerProps) {
  const [own, rest] = splitProps(props, [
    "value", "options", "label", "icon", "placeholder", "tone", "disabled", "mono", "dashed", "check", "groups", "filter", "filterLabel", "width", "onChange", "class",
  ]);
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLElement>();
  const [query, setQuery] = createSignal("");
  const chosen = () => own.options.find((o) => o.value === own.value);
  const shown = createMemo(() => (own.filter === true ? filterOptions(own.options, query()) : [...own.options]));
  const close = () => { setOpen(false); setQuery(""); };
  let list: HTMLDivElement | undefined;
  /** The first option the filter shows that can be chosen. */
  const firstShown = () => shown().find((o) => o.disabled !== true);
  /** The option ArrowDown lands on: the chosen one while the filter shows it, else the first shown. */
  const landing = () => (shown().some((o) => o.value === own.value) ? own.value : firstShown()?.value);
  /** In the filter: ArrowDown goes on to the list; Enter after a filter picks the first match shown. */
  const fieldKeys = (e: KeyboardEvent) => {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.isComposing) return;
    if (e.key === "ArrowDown") {
      const value = landing();
      const at = value === undefined ? null : [...(list?.querySelectorAll<HTMLElement>('[role="option"]') ?? [])].find((o) => o.dataset.value === value);
      if (!at) return;
      e.preventDefault();
      at.focus();
      return;
    }
    const first = e.key === "Enter" && query() !== "" ? firstShown() : undefined;
    if (first === undefined) return;
    e.preventDefault();
    close();
    own.onChange?.(first.value);
  };
  return (
    <div {...rest} class={classes("ui-picker inline-flex min-inline-0 max-inline-full", own.class)}>
      <Chip
        ref={setAnchor}
        caret
        icon={chosen()?.icon ?? own.icon}
        tone={own.tone}
        disabled={own.disabled}
        mono={own.mono}
        dashed={own.dashed}
        label={chosen()?.label ?? own.placeholder ?? own.label}
        aria-label={navWords.t("picker.name", { label: own.label, value: chosen()?.label ?? own.placeholder ?? "" })}
        onPress={() => { if (open()) close(); else setOpen(true); }}
      />
      <Popover open={open()} anchor={anchor()} label={own.label} width={own.width} compactWidth="fill" placement="bottom-start" onClose={close}>
        <div class="flex flex-col gap-2">
          <Show when={own.filter === true}>
            <TextField
              search
              label={own.filterLabel ?? navWords.t("filter")}
              labelHidden
              placeholder={own.filterLabel ?? navWords.t("filter")}
              value={query()}
              autoFocus
              onInput={(v) => { setQuery(v); }}
              onKeyDown={fieldKeys}
            />
            <Show when={shown().length === 0}>
              <p class="m-0 text-xs text-muted" data-part="picker-no-match">{FORM_EN.noMatch}</p>
            </Show>
          </Show>
          <Listbox
            ref={(el) => { list = el; }}
            label={own.label}
            value={own.value}
            options={shown()}
            mono={own.mono}
            check={own.check}
            groups={own.groups}
            detailBelow
            onChange={(v) => { close(); own.onChange?.(v); }}
          />
        </div>
      </Popover>
    </div>
  );
}
