// The log's toolbar (wiki: Log widget, "Find and filter", "Light and dark"; mockup generic/log-*
// `.lg-bar`): the filter field, the level chips with their counts, "44 of 10,000 lines" and Clear
// the filter while filtered, then Find, Time, Wrap, Follow, Copy. A narrow widget (its own
// container under 36rem) moves the chips, Time, Wrap and Copy into ⋯, hiding none. Drawn from the
// component library: TextField, Chip, IconButton, Button, Menu.

import type { LogLevel, LogMatchOptions, LogTimestamps, LogToolbarControl } from "@papote/plugin";
import { createSignal, For, onCleanup, Show, untrack } from "solid-js";
import { Button, IconButton } from "../ui/lib/Button";
import { TextField } from "../ui/lib/fields";
import { Icon } from "../ui/lib/Icon";
import { Chip } from "../ui/lib/layout";
import { Menu, MenuDivider, MenuItem } from "../ui/lib/Menu";
import { cx } from "../ui/lib/native";
import { LEVELS, type FilterState } from "./filter";
import {
  LOG_BAR, LOG_CHIP, LOG_CHIP_GLYPH, LOG_FIELD, LOG_FIELD_BAD, LOG_FIELD_ON, LOG_INPUT, LOG_LEVELS, LOG_MORE, LOG_SHOWN, LOG_SHOWN_OF,
  LOG_SPACER, LOG_TIME_BUTTON, LOG_TOUCH_SQUARE, LOG_WIDE,
} from "./look";
import { t, tn, type LogStringKey } from "./strings";

/** How long typing in the filter settles before the lines are filtered again. */
const FILTER_DELAY_MS = 150;
const TIMES: readonly LogTimestamps[] = ["off", "time", "elapsed"];

export interface ToolbarProps {
  controls: readonly LogToolbarControl[];
  locale: string;
  filter: FilterState;
  filterInvalid: boolean;
  /** Lines shown while a filter is set, null without one. */
  shown: number | null;
  held: number;
  /** Held lines by level. */
  levelCount: (level: LogLevel) => number;
  findOpen: boolean;
  timestamps: LogTimestamps;
  wrap: boolean;
  following: boolean;
  onFilter: (next: { text?: string; options?: Partial<LogMatchOptions>; levels?: readonly LogLevel[] }) => void;
  onFind: () => void;
  onTimestamps: (value: LogTimestamps) => void;
  onWrap: (on: boolean) => void;
  onFollow: (on: boolean) => void;
  onCopy: () => void;
}

const LEVEL_KEY: Record<LogLevel, LogStringKey> = { error: "level.error", warn: "level.warn", info: "level.info", debug: "level.debug", trace: "level.trace" };
const GLYPH: Partial<Record<LogLevel, string>> = { error: "✕", warn: "▲" };

export function LogToolbar(props: ToolbarProps) {
  const has = (c: LogToolbarControl) => props.controls.includes(c);
  const [text, setText] = createSignal(untrack(() => props.filter.text));
  const [moreOpen, setMoreOpen] = createSignal(false);
  const [moreButton, setMoreButton] = createSignal<HTMLButtonElement>();
  let timer: ReturnType<typeof setTimeout> | null = null;
  onCleanup(() => { if (timer !== null) clearTimeout(timer); });
  const typed = (value: string) => {
    setText(value);
    if (timer !== null) clearTimeout(timer);
    timer = setTimeout(() => { timer = null; props.onFilter({ text: value }); }, FILTER_DELAY_MS);
  };

  /** Every level has its chip, held or not: a log of plain lines keeps them (counts at zero). */
  const levels = () => LEVELS;
  const pressed = (l: LogLevel) => props.filter.levels.includes(l);
  const toggleLevel = (l: LogLevel) => {
    const now = props.filter.levels;
    props.onFilter({ levels: now.includes(l) ? now.filter((x) => x !== l) : [...now, l] });
  };
  const counted = (l: LogLevel) => l === "error" || l === "warn";
  const toggleOption = (key: keyof LogMatchOptions) => { props.onFilter({ options: { [key]: !props.filter.options[key] } }); };
  const clear = () => {
    setText("");
    props.onFilter({ text: "", levels: [] });
  };
  const nextTime = () => TIMES[(TIMES.indexOf(props.timestamps) + 1) % TIMES.length] ?? "off";
  const timeLabel = () => t(`log.time.${props.timestamps}`);
  const copyLabel = () => (props.shown === null ? t("log.copy") : tn("log.copyShown", props.shown, props.locale));
  const fmt = (n: number) => new Intl.NumberFormat(props.locale).format(n);

  return (
    <div class={LOG_BAR} role="toolbar" aria-label={t("log.tools")}>
      <Show when={has("filter")}>
        <div class={cx(LOG_FIELD, text() !== "" && LOG_FIELD_ON, props.filterInvalid && LOG_FIELD_BAD)}>
          <Icon name="funnel" />
          <TextField
            class={LOG_INPUT}
            aria-label={t("log.filter")}
            aria-invalid={props.filterInvalid}
            title={props.filterInvalid ? t("log.filterInvalid") : undefined}
            placeholder={t("log.filter")}
            value={text()}
            spellcheck={false}
            onInput={typed}
            onKeyDown={(e) => { if (e.key === "Escape" && text() !== "") { e.preventDefault(); e.stopPropagation(); clear(); } }}
            data-log-filter
          />
          <Show when={text() !== ""}>
            <IconButton icon="case-sensitive" size="small" label={t("find.caseSensitive")} aria-pressed={props.filter.options.caseSensitive} onPress={() => { toggleOption("caseSensitive"); }} data-log-filter-option="caseSensitive" />
            <IconButton icon="whole-word" size="small" label={t("find.wholeWord")} aria-pressed={props.filter.options.wholeWord} onPress={() => { toggleOption("wholeWord"); }} data-log-filter-option="wholeWord" />
            <IconButton icon="regex" size="small" label={t("find.regexp")} aria-pressed={props.filter.options.regexp} onPress={() => { toggleOption("regexp"); }} data-log-filter-option="regexp" />
          </Show>
        </div>
      </Show>
      <Show when={has("levels")}>
        <fieldset class={cx("m-0 min-inline-0 border-0 p-0", LOG_LEVELS, LOG_WIDE)} aria-label={t("log.levels")}>
          <For each={levels()}>
            {(l) => (
              <Chip selected={pressed(l)} onPress={() => { toggleLevel(l); }} class={LOG_CHIP[l === "error" || l === "warn" ? l : "other"]} data-log-level={l}>
                <Show when={GLYPH[l]}>{(g) => <span class={LOG_CHIP_GLYPH} aria-hidden="true">{g()}</span>}</Show>
                {t(LEVEL_KEY[l])}
                <Show when={counted(l)}> <b>{fmt(props.levelCount(l))}</b></Show>
              </Chip>
            )}
          </For>
        </fieldset>
      </Show>
      <Show when={props.shown}>
        {(shown) => (
          <>
            <output class={LOG_SHOWN} data-log-shown>
              {fmt(shown())} <span class={LOG_SHOWN_OF}>{tn("log.ofHeld", props.held, props.locale)}</span>
            </output>
            <IconButton icon="x" size="small" class={LOG_TOUCH_SQUARE} label={t("log.clearFilter")} onPress={clear} data-log-filter-clear />
          </>
        )}
      </Show>
      <span class={LOG_SPACER} />
      <Show when={has("find")}>
        <IconButton
          icon="search"
          size="small"
          class={LOG_TOUCH_SQUARE}
          label={props.shown === null ? t("log.find") : t("log.findFiltered")}
          aria-pressed={props.findOpen}
          onPress={() => { props.onFind(); }}
          data-log-find
        />
      </Show>
      <Show when={has("time")}>
        <Button
          icon="clock"
          size="small"
          emphasis="low"
          class={cx(LOG_TIME_BUTTON, LOG_WIDE)}
          label={timeLabel()}
          title={timeLabel()}
          aria-pressed={props.timestamps !== "off"}
          onPress={() => { props.onTimestamps(nextTime()); }}
          data-log-time={props.timestamps}
        >
          {props.timestamps === "elapsed" ? t("log.elapsed") : t("log.time")}
        </Button>
      </Show>
      <Show when={has("wrap")}>
        <IconButton icon="wrap-text" size="small" class={cx(LOG_TOUCH_SQUARE, LOG_WIDE)} label={t("log.wrap")} aria-pressed={props.wrap} onPress={() => { props.onWrap(!props.wrap); }} data-log-wrap />
      </Show>
      <Show when={has("follow")}>
        <IconButton
          icon="arrow-down-to-line"
          size="small"
          class={LOG_TOUCH_SQUARE}
          label={props.following ? t("log.following") : t("log.follow")}
          aria-pressed={props.following ? "true" : "false"}
          onPress={() => { props.onFollow(!props.following); }}
          data-log-follow
        />
      </Show>
      <Show when={has("copy")}>
        <IconButton icon="copy" size="small" class={cx(LOG_TOUCH_SQUARE, LOG_WIDE)} label={copyLabel()} disabled={props.held === 0} onPress={() => { props.onCopy(); }} data-log-copy />
      </Show>
      <Show when={has("levels") || has("time") || has("wrap") || has("copy")}>
        <IconButton ref={setMoreButton} icon="ellipsis" size="small" class={cx(LOG_TOUCH_SQUARE, LOG_MORE)} label={t("log.more")} onPress={() => { setMoreOpen((v) => !v); }} data-log-more />
        <Menu open={moreOpen()} anchor={moreButton()} label={t("log.more")} onClose={() => { setMoreOpen(false); }} data-log-more-menu>
          <Show when={has("levels")}>
            <For each={levels()}>
              {(l) => (
                <MenuItem
                  label={counted(l) ? t("menu.levelCount", { glyph: GLYPH[l] ?? "", level: t(LEVEL_KEY[l]), count: props.levelCount(l) }, props.locale) : t(LEVEL_KEY[l])}
                  checked={pressed(l)}
                  onSelect={() => { toggleLevel(l); }}
                />
              )}
            </For>
            <MenuDivider />
          </Show>
          <Show when={has("time")}>
            <MenuItem label={t("menu.timestamps")} keys={t(`menu.time.${props.timestamps}`)} onSelect={() => { props.onTimestamps(nextTime()); }} />
          </Show>
          <Show when={has("wrap")}>
            <MenuItem label={t("log.wrap")} checked={props.wrap} onSelect={() => { props.onWrap(!props.wrap); }} />
          </Show>
          <Show when={has("copy")}>
            <MenuItem label={props.shown === null ? t("menu.copyAll") : tn("menu.copyShown", props.shown, props.locale)} disabled={props.held === 0} onSelect={() => { props.onCopy(); }} />
          </Show>
        </Menu>
      </Show>
    </div>
  );
}
