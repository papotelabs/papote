// The log's find bar (wiki: Log widget, "Find and filter"; mockup generic/log-scrolled.html
// `.lg-find`): `role="search"`, under the toolbar. The query with match case, whole word and
// regular expression, "3 of 12" (a polite status), previous and next, close. Enter and Shift
// Enter, F3 and Shift F3 move; Esc closes and gives the log the focus. What it counts is
// finder.ts's, over the lines shown. Drawn from the component library. F3 on the bar's buttons is
// caught by the bar; in the field, by the field only, so one press moves one match.

import type { LogMatchOptions } from "@papote/plugin";
import { For } from "solid-js";
import { IconButton } from "../ui/lib/Button";
import { TextField } from "../ui/lib/fields";
import { Icon } from "../ui/lib/Icon";
import { cx } from "../ui/lib/native";
import type { FindState } from "./finder";
import { LOG_COUNT, LOG_COUNT_BAD, LOG_FIELD, LOG_FIELD_BAD, LOG_FIND_FIELD, LOG_FINDBAR, LOG_INPUT, LOG_SPACER, LOG_TOUCH_SQUARE } from "./look";
import { t, tn, type LogStringKey } from "./strings";

export interface FindBarProps {
  state: FindState;
  invalid: boolean;
  total: number;
  /** More than the cap ("10,000+"). */
  overflow: boolean;
  /** The current match's index, -1 when none. */
  current: number;
  locale: string;
  queryRef: (el: HTMLInputElement) => void;
  onQuery: (query: string) => void;
  onOption: (key: keyof LogMatchOptions) => void;
  onGo: (forward: boolean) => void;
  onClose: () => void;
}

const TOGGLES: { key: keyof LogMatchOptions; label: LogStringKey; icon: string }[] = [
  { key: "caseSensitive", label: "find.caseSensitive", icon: "case-sensitive" },
  { key: "wholeWord", label: "find.wholeWord", icon: "whole-word" },
  { key: "regexp", label: "find.regexp", icon: "regex" },
];

/** What the count says: nothing for no query, the regex's fault, "No matches", "3 of 12", "12 found". */
export function findCountText(p: { query: string; invalid: boolean; total: number; overflow: boolean; current: number }, locale: string): string {
  if (p.query === "") return "";
  if (p.invalid) return t("find.invalid");
  if (p.total === 0) return t("find.none");
  const total = p.overflow ? `${new Intl.NumberFormat(locale).format(p.total)}+` : p.total;
  if (p.current >= 0) return t("find.count", { current: p.current + 1, total }, locale);
  return p.overflow ? tn("find.foundMany", p.total, locale) : tn("find.found", p.total, locale);
}

export function LogFindBar(props: FindBarProps) {
  let field: HTMLInputElement | undefined;
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Enter" || e.key === "F3") {
      e.preventDefault();
      props.onGo(!e.shiftKey);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      props.onClose();
    }
  };
  /** F3 pressed anywhere in the bar but its field (which has its own handler) steps to the next match. */
  const onBarKey = (e: KeyboardEvent) => { if (e.key === "F3" && e.target !== field) onKey(e); };
  const count = () => findCountText({ query: props.state.query, invalid: props.invalid, total: props.total, overflow: props.overflow, current: props.current }, props.locale);
  return (
    <div class={LOG_FINDBAR} role="search" aria-label={t("find.region")} data-log-find-bar ref={(el: HTMLDivElement) => { el.addEventListener("keydown", onBarKey); }}>
      <div class={cx(LOG_FIELD, LOG_FIND_FIELD, props.invalid && LOG_FIELD_BAD)}>
        <Icon name="search" />
        <TextField
          ref={(el: HTMLInputElement) => { field = el; props.queryRef(el); }}
          class={LOG_INPUT}
          aria-label={t("find.query")}
          aria-invalid={props.invalid}
          value={props.state.query}
          spellcheck={false}
          onInput={(v) => { props.onQuery(v); }}
          onKeyDown={onKey}
          data-log-find-query
        />
      </div>
      <For each={TOGGLES}>
        {(toggle) => (
          <IconButton
            icon={toggle.icon}
            size="small"
            class={LOG_TOUCH_SQUARE}
            label={t(toggle.label)}
            aria-pressed={props.state.options[toggle.key]}
            onPress={() => { props.onOption(toggle.key); field?.focus(); }}
            data-log-find-option={toggle.key}
          />
        )}
      </For>
      <span class={props.invalid ? LOG_COUNT_BAD : LOG_COUNT} role="status" aria-live="polite" data-log-find-count>{count()}</span>
      <IconButton icon="arrow-up" size="small" class={LOG_TOUCH_SQUARE} label={t("find.previous")} disabled={props.total === 0} onPress={() => { props.onGo(false); }} data-log-find-previous />
      <IconButton icon="arrow-down" size="small" class={LOG_TOUCH_SQUARE} label={t("find.next")} disabled={props.total === 0} onPress={() => { props.onGo(true); }} data-log-find-next />
      <span class={LOG_SPACER} />
      <IconButton icon="x" size="small" class={LOG_TOUCH_SQUARE} label={t("find.close")} onPress={() => { props.onClose(); }} data-log-find-close />
    </div>
  );
}
