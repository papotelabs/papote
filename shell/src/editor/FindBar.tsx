// The find bar over the editor (Ctrl F; wiki: Files plugin, "Find in one file", mockup
// files/files-tab.html `#find`, files/edge-states.html `#h-find` for a huge file): the query with
// match case, whole word and regex toggles, "n of m", previous and next, close; Ctrl H or the
// chevron adds Replace and Replace all (one undo step). Beside it, the matches marked on the
// scroll bar. What it searches is its engine's: the buffer in the shell (bufferFind.ts), or the
// file on disk in window mode (windowFind.ts), whose count reads "so far" under a progress line
// while the scan runs.

import type { FindOptions } from "@papote/plugin";
import { For, Show } from "solid-js";
import type { SetStoreFunction } from "solid-js/store";
import { Button, IconButton } from "../ui/lib/Button";
import {
  FB_COUNT,
  FB_COUNT_BAD,
  FB_GLYPH,
  FB_IN,
  FB_IN_BAD,
  FB_INPUT,
  FB_PROGRESS,
  FB_PROGRESS_BAR,
  FB_REPLACE,
  FB_ROW,
  FB_TOGGLE,
  FB_TOGGLE_ON,
  FINDBAR,
  FSCROLL,
  FSCROLL_CURRENT,
  FSCROLL_MARK,
  FSCROLL_SCANNED,
} from "./look";
import type { FindEngine, FindModel } from "./find";
import { percent, t, type StringKey } from "./strings";

export interface FindBarProps {
  engine: FindEngine;
  model: FindModel;
  setModel: SetStoreFunction<FindModel>;
  path: string;
  locale: string;
  /** Where the bar's query field is, so Ctrl F can focus it again. */
  queryRef: (el: HTMLInputElement) => void;
  onClose: () => void;
}

const TOGGLES: { key: keyof FindOptions; label: StringKey; glyph: string }[] = [
  { key: "caseSensitive", label: "find.caseSensitive", glyph: "Aa" },
  { key: "wholeWord", label: "find.wholeWord", glyph: "ab" },
  { key: "regexp", label: "find.regexp", glyph: ".*" },
];

export function FindBar(props: FindBarProps) {
  let queryField: HTMLInputElement | undefined;
  const engine = () => props.engine;
  const invalid = () => engine().invalid();
  const scanning = () => engine().progress() !== null;

  const search = (text: string) => {
    props.setModel("query", text);
    engine().changed();
  };
  const toggle = (key: keyof FindOptions) => {
    props.setModel("options", key, (v) => !v);
    engine().changed();
  };
  const go = (forward: boolean) => { engine().go(forward); };

  const countText = () => {
    if (props.model.query === "") return "";
    if (invalid()) return t("find.invalid");
    const failed = engine().failure();
    if (failed !== null) return t("find.failed", { message: failed });
    const total = engine().total();
    const soFar = scanning();
    if (total === 0) return soFar ? t("find.searching") : t("find.countNone");
    const shown = engine().capped() ? `${new Intl.NumberFormat(props.locale).format(total)}+` : total;
    const i = engine().current();
    if (i >= 0) return t(soFar ? "find.countSoFar" : "find.count", { current: i + 1, total: shown }, props.locale);
    if (engine().capped()) return t("find.countMany", { total }, props.locale);
    return t(soFar ? "find.countAwaySoFar" : "find.countAway", { total }, props.locale);
  };
  const bad = () => invalid() || engine().failure() !== null;

  const onQueryKey = (e: KeyboardEvent) => {
    if (e.key === "Enter" || e.key === "F3") {
      e.preventDefault();
      go(!e.shiftKey);
    } else if (e.key === "Escape") {
      e.preventDefault();
      props.onClose();
    }
  };
  const onReplaceKey = (e: KeyboardEvent) => {
    if (e.key === "Enter") {
      e.preventDefault();
      engine().replaceNext();
    } else if (e.key === "Escape") {
      e.preventDefault();
      props.onClose();
    }
  };
  const noReplace = () => !engine().canReplace() || engine().total() === 0;

  return (
    <>
      <div class={FINDBAR} role="search" aria-label={t("find.region", { path: props.path })} data-find-bar>
        <div class={FB_ROW}>
          <IconButton
            icon="chevron-right"
            label={t("find.toggleReplace")}
            aria-expanded={props.model.showReplace}
            onPress={() => { props.setModel("showReplace", (v) => !v); }}
          />
          <div class={invalid() ? FB_IN_BAD : FB_IN}>
            <input
              class={FB_INPUT}
              ref={(el) => { queryField = el; props.queryRef(el); }}
              aria-label={t("find.query")}
              aria-invalid={invalid()}
              value={props.model.query}
              spellcheck={false}
              data-find-query
              onInput={(e) => { search(e.currentTarget.value); }}
              onKeyDown={onQueryKey}
            />
            <For each={TOGGLES}>
              {(toggleDef) => (
                <button
                  type="button"
                  class={props.model.options[toggleDef.key] ? FB_TOGGLE_ON : FB_TOGGLE}
                  aria-pressed={props.model.options[toggleDef.key]}
                  aria-label={t(toggleDef.label)}
                  title={t(toggleDef.label)}
                  data-find-option={toggleDef.key}
                  onClick={() => { toggle(toggleDef.key); queryField?.focus(); }}
                >
                  <span class={FB_GLYPH} data-glyph={toggleDef.glyph} aria-hidden="true" />
                </button>
              )}
            </For>
          </div>
          <span class={bad() ? FB_COUNT_BAD : FB_COUNT} aria-live="polite" data-find-count data-scanning={scanning() ? "true" : undefined}>
            {countText()}
          </span>
          <IconButton icon="arrow-up" label={t("find.previous")} disabled={engine().total() === 0} onPress={() => { go(false); }} data-find-previous />
          <IconButton icon="arrow-down" label={t("find.next")} disabled={engine().total() === 0 && !scanning()} onPress={() => { go(true); }} data-find-next />
          <IconButton icon="x" label={t("find.close")} onPress={() => { props.onClose(); }} data-find-close />
        </div>
        <Show when={engine().progress()} keyed>
          {(fraction) => (
            <div
              class={FB_PROGRESS}
              role="progressbar"
              aria-label={t("find.scanning")}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.round(fraction * 100)}
              aria-valuetext={percent(fraction, props.locale)}
              data-find-progress
            >
              <i class={FB_PROGRESS_BAR} style={{ "inline-size": `${fraction * 100}%` }} />
            </div>
          )}
        </Show>
        <Show when={props.model.showReplace}>
          <div class={FB_REPLACE}>
            <div class={FB_IN}>
              <input
                class={FB_INPUT}
                aria-label={t("find.replace")}
                value={props.model.replace}
                spellcheck={false}
                disabled={!engine().canReplace()}
                data-find-replace
                onInput={(e) => { props.setModel("replace", e.currentTarget.value); }}
                onKeyDown={onReplaceKey}
              />
            </div>
            <Button disabled={noReplace()} onPress={() => { engine().replaceNext(); }}>
              {t("find.replaceOne")}
            </Button>
            <Button disabled={noReplace()} onPress={() => { engine().replaceAll(); }} data-find-replace-all>
              {t("find.replaceAll")}
            </Button>
          </div>
        </Show>
      </div>
      <div class={FSCROLL} aria-hidden="true">
        <Show when={engine().progress()} keyed>
          {(fraction) => <span class={FSCROLL_SCANNED} style={{ "block-size": `${fraction * 100}%` }} />}
        </Show>
        <For each={engine().ruler().marks}>{(at) => <span class={FSCROLL_MARK} style={{ "inset-block-start": `${at * 100}%` }} />}</For>
        <Show when={engine().ruler().current} keyed>
          {(at) => <span class={FSCROLL_CURRENT} style={{ "inset-block-start": `${at * 100}%` }} />}
        </Show>
      </div>
    </>
  );
}
