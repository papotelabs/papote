// `ui-icon-picker`: a grid of icons, one chosen (a dashboard's, a terminal profile's). A radio
// group: one tab stop, ← → ↑ ↓ Home End move the choice, as native radios do. Each button names its
// icon (`labels`, else the name with spaces) in its accessible name and tooltip. The caller owns the
// value. The names to offer come from the SDK's one catalogue (`ICON_CATALOGUE`) unless the view
// gives its own.

import { For, createUniqueId, splitProps } from "solid-js";
import { FieldFrame, noteAttrs, type Notes } from "./FieldNote";
import { iconName } from "./formModel";
import { Icon } from "./Icon";
import { DISABLED, FOCUS_INSET, TOUCH } from "./look";
import { classes, cx, type Native } from "./native";

const CELL = cx(
  "ui-icon-choice inline-flex cursor-pointer items-center justify-center rounded-sm border border-transparent bg-transparent p-[0.4rem] text-text",
  "hover:bg-surface-2 aria-checked:border-accent-line aria-checked:bg-accent-soft aria-checked:text-accent-text",
  FOCUS_INSET,
  DISABLED,
  TOUCH,
);

/** The stop a key moves to from stop `at` of `n`, or null when the key moves nothing. */
function targetStop(key: string, at: number, n: number): number | null {
  if (key === "ArrowRight" || key === "ArrowDown") return (at + 1) % n;
  if (key === "ArrowLeft" || key === "ArrowUp") return (at - 1 + n) % n;
  if (key === "Home") return 0;
  if (key === "End") return n - 1;
  return null;
}

export interface IconPickerProps extends Notes, Native<HTMLDivElement> {
  label: string;
  value: string;
  icons: readonly string[];
  labels: Readonly<Record<string, string>>;
  disabled?: boolean;
  onChange?: (name: string) => void;
}

export function IconPicker(props: IconPickerProps) {
  const [own, rest] = splitProps(props, ["label", "value", "icons", "labels", "disabled", "hint", "error", "onChange", "class"]);
  const id = createUniqueId();
  let root: HTMLDivElement | undefined;
  const stop = () => Math.max(0, own.icons.indexOf(own.value));
  const go = (to: number) => {
    const name = own.icons[to];
    if (name === undefined) return;
    own.onChange?.(name);
    queueMicrotask(() => { root?.querySelectorAll<HTMLElement>("[role=radio]")[to]?.focus(); });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const n = own.icons.length;
    if (n === 0 || e.altKey || e.ctrlKey || e.metaKey) return;
    const at = stop();
    const to = targetStop(e.key, at, n);
    if (to === null) return;
    e.preventDefault();
    go(to);
  };
  return (
    <FieldFrame id={`${id}-note`} label={own.label} hint={own.hint} error={own.error}>
      <div
        {...rest}
        ref={(el) => {
          root = el;
          if (typeof rest.ref === "function") rest.ref(el);
        }}
        class={classes("ui-icon-picker flex flex-wrap gap-1", own.class)}
        role="radiogroup"
        tabindex="-1"
        aria-label={own.label}
        aria-disabled={own.disabled === true ? "true" : undefined}
        {...noteAttrs(`${id}-note`, own)}
        onKeyDown={onKeyDown}
      >
        <For each={own.icons}>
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
    </FieldFrame>
  );
}
