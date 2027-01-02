// `ui-icon-picker`: a grid of icons, one chosen (a dashboard's, a terminal profile's). A radio
// group: one tab stop, ← → ↑ ↓ Home End move the choice, as native radios do. Each button names its
// icon (`labels`, else the name with spaces) in its accessible name and tooltip. The caller owns the
// value; one it does not list is drawn first. With no `icons` it offers the whole Lucide library
// (lucide/library.ts, its common icons until the chunk arrives). A long list (iconPickerModel.ts)
// gets a search field over names, labels and Lucide's tags, a count, and a scrolling grid drawn in
// batches, opening with the chosen icon in sight; a short one is a plain wrapping grid.

import { For, Show, createMemo, createSignal, createUniqueId, onMount, splitProps, untrack } from "solid-js";
import { COMMON_ICONS } from "@papote/plugin";
import { fill } from "../../state/catalog";
import { TextField } from "./fields";
import { FieldFrame, noteAttrs, type Notes } from "./FieldNote";
import { iconName, iconsWithChosen } from "./formModel";
import { FORM_EN } from "./formStrings";
import { Icon } from "./Icon";
import { BATCH, LONG_LIST, matchIcons, pinChosen, searchText, targetStop } from "./iconPickerModel";
import { DISABLED, FOCUS_INSET, TOUCH } from "./look";
import { lucideDrawings, lucideTags } from "./lucide/library";
import { classes, cx, type Native } from "./native";

const CELL = cx(
  "ui-icon-choice inline-flex cursor-pointer items-center justify-center rounded-sm border border-transparent bg-transparent p-[0.4rem] text-text",
  "hover:bg-surface-2 aria-checked:border-accent-line aria-checked:bg-accent-soft aria-checked:text-accent-text",
  FOCUS_INSET,
  DISABLED,
  TOUCH,
);

export interface IconPickerProps extends Notes, Native<HTMLDivElement> {
  label: string;
  value: string;
  /** The names offered; absent: the whole library. */
  icons?: readonly string[];
  labels: Readonly<Record<string, string>>;
  disabled?: boolean;
  onChange?: (name: string) => void;
}

export function IconPicker(props: IconPickerProps) {
  const [own, rest] = splitProps(props, ["label", "value", "icons", "labels", "disabled", "hint", "error", "onChange", "class"]);
  const id = createUniqueId();
  let root: HTMLDivElement | undefined;
  const whole = () => own.icons === undefined;
  const base = (): readonly string[] => own.icons ?? lucideDrawings.value()?.names ?? COMMON_ICONS;
  const long = () => whole() || base().length > LONG_LIST;
  // The choice the picker opened on: a long list keeps it in sight, and a later choice moves nothing.
  const opened = untrack(() => own.value);
  const [query, setQuery] = createSignal("");
  const [limit, setLimit] = createSignal(BATCH);
  const textOf = createMemo(() => {
    const tags = lucideTags.value();
    const labels = own.labels;
    return (name: string) => searchText(name, Object.hasOwn(labels, name) ? labels[name] : undefined, tags?.get(name));
  });
  const ordered = createMemo(() => iconsWithChosen(long() ? pinChosen(base(), opened) : base(), own.value));
  const shown = createMemo(() => (long() ? matchIcons(ordered(), query(), textOf()) : ordered()));
  const drawn = createMemo(() => (long() ? shown().slice(0, limit()) : shown()));
  const stop = createMemo(() => Math.max(0, shown().indexOf(own.value)));
  const count = () => (shown().length === 1 ? FORM_EN.iconCountOne : fill(FORM_EN.iconCount, { count: shown().length }));
  onMount(() => {
    if (whole()) void lucideDrawings.load();
    if (long()) void lucideTags.load();
  });
  const go = (to: number) => {
    const name = shown()[to];
    if (name === undefined) return;
    if (to >= limit()) setLimit(to + 1);
    own.onChange?.(name);
    queueMicrotask(() => { root?.querySelectorAll<HTMLElement>("[role=radio]")[to]?.focus(); });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const n = shown().length;
    if (n === 0 || e.altKey || e.ctrlKey || e.metaKey) return;
    const to = targetStop(e.key, stop(), n);
    if (to === null) return;
    e.preventDefault();
    go(to);
  };
  const onScroll = (e: Event & { currentTarget: HTMLDivElement }) => {
    const el = e.currentTarget;
    if (el.scrollTop + el.clientHeight >= el.scrollHeight - 64 && limit() < shown().length) setLimit((l) => l + BATCH);
  };
  const grid = () => (
    <div
      {...rest}
      ref={(el) => {
        root = el;
        if (typeof rest.ref === "function") rest.ref(el);
      }}
      class={classes(cx("ui-icon-picker flex flex-wrap gap-1", long() && "relative content-start overflow-y-auto max-block-[16rem]"), own.class)}
      role="radiogroup"
      tabindex="-1"
      aria-label={own.label}
      aria-disabled={own.disabled === true ? "true" : undefined}
      {...noteAttrs(`${id}-note`, own)}
      onKeyDown={onKeyDown}
      onScroll={onScroll}
    >
      <For each={drawn()}>
        {(name, i) => (
          <button
            type="button"
            role="radio"
            class={CELL}
            aria-checked={name === own.value}
            aria-label={iconName(name, own.labels)}
            title={iconName(name, own.labels)}
            tabindex={i() === stop() ? 0 : -1}
            disabled={own.disabled ?? false}
            data-icon-name={name}
            onClick={() => { go(i()); }}
          >
            <Icon name={name} />
          </button>
        )}
      </For>
    </div>
  );
  return (
    <FieldFrame id={`${id}-note`} label={own.label} hint={own.hint} error={own.error}>
      <Show when={long()} fallback={grid()}>
        <div class="ui-icon-picker-long flex min-inline-0 flex-col gap-1">
          <TextField
            search
            label={FORM_EN.searchIcons}
            labelHidden
            placeholder={FORM_EN.searchIcons}
            value={query()}
            disabled={own.disabled}
            onInput={(v) => { setQuery(v); setLimit(BATCH); }}
          />
          <p class="m-0 text-xs text-muted" role="status" data-part="icon-count">
            {shown().length === 0 ? FORM_EN.noMatch : count()}
          </p>
          {grid()}
        </div>
      </Show>
    </FieldFrame>
  );
}
