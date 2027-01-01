// `ui-listbox`: a list of choices whose items carry an icon, a label, a badge, a note and a
// trailing text, drawn inline or in a Popover (a picker: a Chip with `caret` opens it), in runs
// under group headings. One item takes focus at a time (the chosen one first): ↑ ↓ Home End and
// typed letters move it across the groups, Enter, Space or a click choose it. Disabled items stay
// reachable, so they are read, but cannot be chosen. The caller owns the value: a choice calls back
// and the caller sets `value` back (and closes its popover). An option may carry a toggle (a star)
// at its row's end, apart from the choice (`onOptionToggle`): a click on it, or Shift+Enter on the
// option, which its description names. Its looks: listboxLook.ts.

import { Index, Show, createMemo, createSignal, createUniqueId, splitProps, type JSX } from "solid-js";
import { Icon } from "./Icon";
import { Badge } from "./layout";
import {
  CHECK_END, GROUP_HEADING, GROUP_TRAILING, ITEM, ITEM_DETAIL_BELOW, ITEM_LABEL, ITEM_LABEL_MONO, ITEM_TEXT, ITEM_TEXT_LABEL, ITEM_TOGGLE, ITEM_TOP, ITEM_TRAILING, LEAD_COLUMN,
  listboxRuns, type ListboxHeading, type ListboxRun,
} from "./listboxLook";
import { classes, cx, type Native } from "./native";
import type { FullChoice } from "./RadioGroup";
import { Typeahead, moveIndex, typeaheadIndex } from "./roving";
import { lib as lt } from "./libStrings";

/** The key that presses the focused option's toggle (ARIA's `aria-keyshortcuts` form). */
const TOGGLE_KEY = "Shift+Enter";

export interface ListboxProps extends Native<HTMLDivElement> {
  value?: string;
  options: readonly FullChoice[];
  /** The list's accessible name; or give `aria-labelledby`. */
  label?: string;
  disabled?: boolean;
  onChange?: (value: string) => void;
  /**
   * An item's `detail` as a second line under its label, wrapping, as the plugin contract's
   * `ui-listbox` draws it; without, a short note at the end of the label's line (the shell's own pickers).
   */
  detailBelow?: boolean;
  /** Drawn in an item's icon place instead of a Lucide icon (the shell's own glyphs). Not in the plugin contract. */
  lead?: (option: FullChoice) => JSX.Element;
  /** The labels in the code font (branches, hashes). */
  mono?: boolean;
  /** `start`: the chosen item's check in a leading column, where the others show their icon; `end` (the default): after the label. */
  check?: "start" | "end";
  /** The headings of the options' `group`s; see listboxRuns. */
  groups?: readonly ListboxHeading[];
  /** An option's toggle pressed, with the state asked for: without it no toggle is drawn. */
  onOptionToggle?: (value: string, pressed: boolean) => void;
}

export function Listbox(props: ListboxProps) {
  const [own, rest] = splitProps(props, ["value", "options", "label", "disabled", "onChange", "lead", "detailBelow", "mono", "check", "groups", "onOptionToggle", "class", "onKeyDown"]);
  let root: HTMLDivElement | undefined;
  const headingId = createUniqueId();
  const chosenIndex = createMemo(() => own.options.findIndex((o) => o.value === own.value));
  const runs = createMemo(() => listboxRuns(own.options.map((o) => o.group), own.groups ?? []));
  const [moved, setMoved] = createSignal<number | null>(null);
  /** The item that takes focus: the one the keys last moved to, else the chosen one, else the first. */
  const active = createMemo(() => {
    const m = moved();
    if (m !== null && m < own.options.length) return m;
    const c = chosenIndex();
    return Math.max(c, 0);
  });
  const off = (o: FullChoice) => (own.disabled ?? false) || (o.disabled ?? false);
  const atStart = () => own.check === "start";
  const choose = (i: number) => {
    const o = own.options[i];
    if (!o || off(o)) return;
    setMoved(i);
    own.onChange?.(o.value);
  };
  const focusAt = (i: number) => {
    setMoved(i);
    root?.querySelectorAll<HTMLElement>("[role=option]")[i]?.focus();
  };
  const search = new Typeahead();
  const onKey = (e: KeyboardEvent & { currentTarget: HTMLDivElement; target: Element }) => {
    if (typeof own.onKeyDown === "function") own.onKeyDown(e);
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
    const at = active();
    if (e.key === "Enter" && e.shiftKey && toggleOf(at) !== undefined) {
      e.preventDefault();
      flip(at);
      return;
    }
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      choose(at);
      return;
    }
    const to = moveIndex(own.options.length, at, e.key, "vertical");
    if (to !== null) {
      e.preventDefault();
      focusAt(to);
      return;
    }
    if (e.key.length !== 1) return;
    const typed = search.type(e.key);
    // A first letter looks past the current item; more letters may match it still.
    const hit = typeaheadIndex(own.options.map((o) => o.label), typed.length > 1 ? at - 1 : at, typed);
    if (hit !== null) {
      e.preventDefault();
      focusAt(hit);
    }
  };

  type Opt = () => FullChoice;
  const badge = (o: Opt) => <Show when={o().badge}>{(b) => <>{" "}<Badge tone={o().badgeTone}>{b()}</Badge></>}</Show>;
  const labelClass = (base: string) => cx(base, own.mono === true && ITEM_LABEL_MONO);
  /** The icon place before the label (`check: "end"`), or the leading column (`start`): the check when chosen, else the icon. */
  const leading = (o: Opt) => {
    // Drawn again when the option at this index changes (a filtered list), as the icon is.
    const icon = () => <Show when={own.lead} fallback={<Icon name={o().icon ?? null} />}>{(lead) => <>{lead()(o())}</>}</Show>;
    return (
      <Show when={atStart()} fallback={icon()}>
        <span class={LEAD_COLUMN} aria-hidden="true">
          <Show when={o().value === own.value} fallback={icon()}>✓</Show>
        </span>
      </Show>
    );
  };
  const text = (o: Opt) => (
    <Show
      when={own.detailBelow === true}
      fallback={
        <>
          <span class={labelClass(ITEM_LABEL)}>{o().label}{badge(o)}</span>
          <Show when={o().detail}>{(d) => <span class="text-xs whitespace-nowrap text-muted">{d()}</span>}</Show>
        </>
      }
    >
      <span class={ITEM_TEXT}>
        <span class={labelClass(ITEM_TEXT_LABEL)}>{o().label}{badge(o)}</span>
        <Show when={o().detail}>{(d) => <span class={ITEM_DETAIL_BELOW}>{d()}</span>}</Show>
      </span>
    </Show>
  );
  /** The toggle of the option at `i`, when the list draws toggles and it has one. */
  const toggleOf = (i: number) => (own.onOptionToggle === undefined ? undefined : own.options[i]?.toggle);
  const flip = (i: number) => {
    const o = own.options[i];
    const t = toggleOf(i);
    if (!o || !t || own.disabled === true) return;
    own.onOptionToggle?.(o.value, !t.pressed);
  };
  /**
   * An option's toggle: a mark at the row's end that a click presses, and no control of its own (an
   * option holds none: axe's nested-interactive). From the keyboard, Shift+Enter on the option
   * presses it; the option's description names it and the key. A click on it is not the choice.
   */
  const toggle = (o: Opt, index: number) => (
    <Show when={toggleOf(index)}>
      {(t) => (
        <>
          <span
            class={ITEM_TOGGLE}
            aria-hidden="true"
            data-pressed={t().pressed ? "" : undefined}
            data-toggle={o().value}
            onClick={(e) => {
              e.stopPropagation();
              flip(index);
            }}
          >
            <Icon name={t().icon} />
          </span>
          <span id={`${headingId}-t${String(index)}`} hidden>{lt("listbox.toggle", { label: t().label, key: TOGGLE_KEY })}</span>
        </>
      )}
    </Show>
  );
  const Item = (p: { index: number }) => {
    const o = () => own.options[p.index] ?? { value: "", label: "" };
    return (
      <div
        class={cx(ITEM, own.detailBelow === true && !atStart() && ITEM_TOP)}
        role="option"
        tabindex={p.index === active() ? 0 : -1}
        aria-selected={o().value === own.value}
        aria-disabled={off(o()) ? "true" : undefined}
        aria-describedby={toggleOf(p.index) ? `${headingId}-t${String(p.index)}` : undefined}
        aria-keyshortcuts={toggleOf(p.index) ? TOGGLE_KEY : undefined}
        data-value={o().value}
        onClick={() => { choose(p.index); }}
        onFocus={() => { setMoved(p.index); }}
      >
        {leading(o)}
        {text(o)}
        <Show when={o().trailing}>{(t) => <span class={ITEM_TRAILING}>{t()}</span>}</Show>
        {toggle(o, p.index)}
        <Show when={!atStart()}>
          <span class={CHECK_END} aria-hidden="true">{o().value === own.value ? "✓" : ""}</span>
        </Show>
      </div>
    );
  };
  /** A run's items, in a group named by its heading when it has one; else straight in the list. */
  const Run = (p: { run: ListboxRun; n: number }) => {
    const indices = () => Array.from({ length: p.run.end - p.run.start }, (_, k) => p.run.start + k);
    const items = () => <Index each={indices()}>{(i) => <Item index={i()} />}</Index>;
    return (
      <Show when={p.run.heading} fallback={items()}>
        {(h) => (
          <div role="group" class="ui-listbox-group flex flex-col gap-px" aria-labelledby={`${headingId}-${p.n}`} data-group={h().key}>
            <div class={GROUP_HEADING} id={`${headingId}-${p.n}`}>
              <span>{h().label}</span>
              <Show when={h().trailing}>{(t) => <span class={GROUP_TRAILING}>{t()}</span>}</Show>
            </div>
            {items()}
          </div>
        )}
      </Show>
    );
  };
  return (
    <div
      {...rest}
      ref={(el) => {
        root = el;
        if (typeof rest.ref === "function") rest.ref(el);
      }}
      class={classes("ui-listbox flex flex-col gap-px min-inline-0", own.class)}
      role="listbox"
      tabindex="-1"
      aria-label={own.label ?? rest["aria-label"]}
      aria-disabled={own.disabled === true ? "true" : undefined}
      onKeyDown={onKey}
    >
      <Index each={runs()}>{(r, n) => <Run run={r()} n={n} />}</Index>
    </div>
  );
}
