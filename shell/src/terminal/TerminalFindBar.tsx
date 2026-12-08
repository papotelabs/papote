// The terminal's find bar (wiki: Terminal widget, "Find"; the log's, Log widget "Find and filter"):
// `role="search"`, over the screen at the top end. The query with match case, whole word and
// regular expression, "3 of 12", previous and next, close. Enter and Shift Enter step; Esc closes
// and gives the terminal the focus. The count is not a live region: the widget's polite region
// says it, paced (find.ts). Drawn from the component library.

import type { TerminalMatchOptions } from "@papote/plugin";
import { For, onCleanup } from "solid-js";
import { IconButton } from "../ui/lib/Button";
import { TextField } from "../ui/lib/fields";
import { Icon } from "../ui/lib/Icon";
import { cx } from "../ui/lib/native";
import type { TerminalFind } from "./find";
import { isFindKey } from "./input";
import { TERM_FIND_BUTTON, TERM_FIND_COUNT, TERM_FIND_COUNT_BAD, TERM_FIND_FIELD, TERM_FIND_FIELD_BAD, TERM_FIND_INPUT, TERM_FINDBAR } from "./look";
import { t, type TermStringKey } from "./strings";

export interface TerminalFindBarProps {
  find: TerminalFind;
  queryRef: (el: HTMLInputElement) => void;
  /** Esc or the close button: the bar closes and the terminal takes the focus. */
  onClose: () => void;
}

const TOGGLES: { key: keyof TerminalMatchOptions; label: TermStringKey; icon: string }[] = [
  { key: "caseSensitive", label: "term.find.caseSensitive", icon: "case-sensitive" },
  { key: "wholeWord", label: "term.find.wholeWord", icon: "whole-word" },
  { key: "regexp", label: "term.find.regexp", icon: "regex" },
];

export function TerminalFindBar(props: TerminalFindBarProps) {
  let field: HTMLInputElement | undefined;
  const none = () => (props.find.results()?.count ?? 0) === 0;
  const onKey = (e: KeyboardEvent) => {
    // Enter moves from the query field only: on a button it presses that button.
    if (e.key === "Enter" && e.target === field) {
      e.preventDefault();
      props.find.go(!e.shiftKey, true);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      props.onClose();
    } else if (isFindKey(e)) {
      e.preventDefault();
      field?.select();
    }
  };
  return (
    <div
      ref={(bar) => {
        // Keys of every control in the bar are handled once here; the bar itself is not interactive.
        bar.addEventListener("keydown", onKey);
        onCleanup(() => { bar.removeEventListener("keydown", onKey); });
      }}
      class={TERM_FINDBAR}
      role="search"
      aria-label={t("term.find.region")}
      data-terminal-find-bar=""
    >
      <div class={cx(TERM_FIND_FIELD, props.find.invalid() && TERM_FIND_FIELD_BAD)}>
        <Icon name="search" />
        <TextField
          ref={(el: HTMLInputElement) => { field = el; props.queryRef(el); }}
          class={TERM_FIND_INPUT}
          aria-label={t("term.find.query")}
          aria-invalid={props.find.invalid()}
          value={props.find.state().query}
          spellcheck={false}
          onInput={(v) => { props.find.setQuery(v); }}
          data-terminal-find-query=""
        />
      </div>
      <For each={TOGGLES}>
        {(toggle) => (
          <IconButton
            icon={toggle.icon}
            size="small"
            class={TERM_FIND_BUTTON}
            label={t(toggle.label)}
            aria-pressed={props.find.state().options[toggle.key]}
            onPress={() => { props.find.toggle(toggle.key); field?.focus(); }}
            data-terminal-find-option={toggle.key}
          />
        )}
      </For>
      <span class={props.find.invalid() ? TERM_FIND_COUNT_BAD : TERM_FIND_COUNT} data-terminal-find-count="">{props.find.countText()}</span>
      <IconButton icon="arrow-up" size="small" class={TERM_FIND_BUTTON} label={t("term.find.previous")} disabled={none()} onPress={() => { props.find.go(false, true); }} data-terminal-find-previous="" />
      <IconButton icon="arrow-down" size="small" class={TERM_FIND_BUTTON} label={t("term.find.next")} disabled={none()} onPress={() => { props.find.go(true, true); }} data-terminal-find-next="" />
      <IconButton icon="x" size="small" class={TERM_FIND_BUTTON} label={t("term.find.close")} onPress={() => { props.onClose(); }} data-terminal-find-close="" />
    </div>
  );
}
