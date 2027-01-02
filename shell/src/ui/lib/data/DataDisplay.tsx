// The library's key-value list, stat tile, card, findings list and file icon: `ui-kv`, `ui-stat`,
// `ui-card`, `ui-findings` and `ui-file-icon` of the plugin contract (packages/plugin/src/data.ts),
// for plugin views and the shell alike. None keeps state but a findings group's fold (kept under
// `keep` when given); the findings list sends only `onOpen`.

import { For, Show, children, createMemo, splitProps, type JSX } from "solid-js";
import { fileIconOf, type Finding, type FindingGroup, type Severity, type Tone, type Trend } from "@papote/plugin";
import { Icon } from "../Icon";
import { TONE_TEXT } from "../look";
import { Heading } from "../layout";
import { classes, cx, toneAttr, type Native } from "../native";
import { CARD, FINDINGS, KV, SEVERITY_ICON, SEVERITY_TEXT, STAT, TREND_ICON } from "./dataLook";
import { severityCounts } from "./dataModel";
import { dt, severityWord } from "./dataStrings";
import { useKept } from "../useKept";

/** A key-value list: a `<dl>`, its children the pairs ({@link KvItem}). */
export function Kv(props: Native<HTMLDListElement> & { layout?: "inline" | "stacked"; children?: JSX.Element }) {
  const [own, rest] = splitProps(props, ["layout", "children", "class"]);
  return <dl {...rest} class={classes(own.layout === "stacked" ? KV.stacked : KV.inline, own.class)}>{own.children}</dl>;
}

/** One pair: the name, then the value (`children`). In the two-column layout the pair's wrapper takes no box of its own. */
export function KvItem(props: { label: string; mono?: boolean; layout?: "inline" | "stacked"; children?: JSX.Element }) {
  return (
    <div class={props.layout === "stacked" ? "flex flex-col gap-[0.1rem]" : "contents"}>
      <dt class={KV.dt}>{props.label}</dt>
      <dd class={cx(KV.dd, props.mono === true && KV.mono)}>{props.children}</dd>
    </div>
  );
}

const DELTA_TONE: Record<Tone, string> = { ...TONE_TEXT, neutral: "text-muted" };

/** A stat tile: `label`, `value`, an optional `delta` with its trend arrow, an optional `hint`. */
export function Stat(props: { label: string; value: string; delta?: string; trend?: Trend; deltaTone?: Tone; hint?: string; tone?: Tone }) {
  return (
    <fieldset class={STAT.tile} aria-label={props.label} data-tone={toneAttr(props.tone)}>
      <p class={STAT.label}>{props.label}</p>
      <p class={cx(STAT.value, TONE_TEXT[toneAttr(props.tone)])}>{props.value}</p>
      <Show when={props.delta}>
        {(delta) => (
          <p class={cx(STAT.delta, DELTA_TONE[toneAttr(props.deltaTone)])} data-trend={props.trend}>
            <Show when={props.trend}>{(t) => <Icon name={TREND_ICON[t()]} />}</Show>
            {delta()}
          </p>
        )}
      </Show>
      <Show when={props.hint}>{(hint) => <p class={STAT.hint}>{hint()}</p>}</Show>
    </fieldset>
  );
}

/**
 * A card, a bordered box: the head (`title`, `subtitle`, `actions`, or the caller's own `header`
 * instead of the titles) over the `children` body. Named by its `title`, else `label`, it is a
 * region (`<section>`); with neither, a plain box. Without a title, a header or actions it has
 * no head.
 */
export function Card(props: {
  title?: string;
  subtitle?: string;
  icon?: string;
  level: 2 | 3 | 4 | 5 | 6;
  label?: string;
  header?: JSX.Element;
  actions?: JSX.Element;
  children?: JSX.Element;
}) {
  // Resolved once: the caller's JSX is made once per change, not once per read.
  const header = children(() => props.header);
  const hasHeader = () => header.toArray().length > 0;
  const name = () => props.title || props.label || undefined;
  const titles = () => !hasHeader() && Boolean(props.title);
  const head = () => hasHeader() || titles() || props.actions !== undefined;
  const inside = () => (
    <>
      <Show when={head()}>
        <header class={CARD.head}>
          <Show when={hasHeader()} fallback={<Show when={titles()}><CardTitles {...props} /></Show>}>
            <div class={CARD.header}>{header()}</div>
          </Show>
          <Show when={props.actions}>{(a) => <div class={CARD.actions}>{a()}</div>}</Show>
        </header>
      </Show>
      <div class={CARD.body}>{props.children}</div>
    </>
  );
  return (
    <Show when={name()} fallback={<div class={CARD.card}>{inside()}</div>}>
      {(n) => <section class={CARD.card} aria-label={n()}>{inside()}</section>}
    </Show>
  );
}

function CardTitles(props: { title?: string; subtitle?: string; icon?: string; level: 2 | 3 | 4 | 5 | 6 }) {
  return (
    <div class={CARD.titles}>
      <Heading level={props.level}>
        <span class={CARD.title}>
          <Show when={props.icon}>{(name) => <Icon name={name()} />}</Show>
          {props.title}
        </span>
      </Heading>
      <Show when={props.subtitle}>{(s) => <p class={CARD.subtitle}>{s()}</p>}</Show>
    </div>
  );
}

function SeverityMark(props: { severity: Severity }) {
  return (
    <span class={cx("inline-flex flex-none", SEVERITY_TEXT[props.severity])} role="img" aria-label={severityWord(props.severity)}>
      <Icon name={SEVERITY_ICON[props.severity]} />
    </span>
  );
}

function locationText(f: Finding): string {
  const at = f.location;
  if (!at) return "";
  if (at.line === undefined) return at.path;
  // A line and a column as written in a path, never grouped by the locale (1234, not 1,234).
  const line = String(at.line);
  return at.column === undefined ? dt("location.line", { path: at.path, line }) : dt("location.column", { path: at.path, line, column: String(at.column) });
}

/** The most folded groups kept: the last folded are kept. */
const MAX_FOLDED = 200;

/** Kept folded groups: their keys. */
const readFolded = (value: unknown): readonly string[] | undefined =>
  (Array.isArray(value) && value.every((k) => typeof k === "string") ? value.slice(-MAX_FOLDED) : undefined);

/**
 * Findings in groups: each group a disclosure (open) headed by its name and the counts of its
 * severities, its rows worst first, each a severity mark, the message, the source and the location
 * as a button that calls `onOpen`. `empty` is the line without a finding. With `keep` (useKept.ts),
 * the groups the person folded are kept, by key.
 */
export function Findings(props: { label: string; groups: readonly FindingGroup[]; empty?: string; onOpen: (key: string, group: string) => void; keep?: string }) {
  // Drawn per group key, not per group object: a view sends new objects with each update, and a
  // group the person folded stays folded.
  const keys = createMemo(() => props.groups.map((g) => g.key));
  const byKey = createMemo(() => new Map(props.groups.map((g) => [g.key, g])));
  const [folded, setFolded] = useKept<readonly string[]>(() => props.keep, "folded", [], readFolded);
  const fold = (key: string, open: boolean) => {
    const rest = folded().filter((k) => k !== key);
    setFolded(open ? rest : [...rest, key].slice(-MAX_FOLDED));
  };
  return (
    <section class={FINDINGS.list} aria-label={props.label}>
      <Show when={props.groups.some((g) => g.items.length > 0)} fallback={<Show when={props.empty}>{(e) => <p class="m-0 text-sm text-muted">{e()}</p>}</Show>}>
        <For each={keys()}>
          {(key) => <Show when={byKey().get(key)}>{(group) => <FindingsGroup group={group()} open={!folded().includes(key)} onFold={(open) => { fold(key, open); }} onOpen={props.onOpen} />}</Show>}
        </For>
      </Show>
    </section>
  );
}

/** One group of {@link Findings}: a disclosure, open until the person folds it. */
function FindingsGroup(props: { group: FindingGroup; open: boolean; onFold: (open: boolean) => void; onOpen: (key: string, group: string) => void }) {
  return (
    <details
      class={FINDINGS.group}
      open={props.open}
      data-group={props.group.key}
      onToggle={(e) => { if (e.currentTarget.open !== props.open) props.onFold(e.currentTarget.open); }}
    >
      <summary class={FINDINGS.head}>
        <span class={FINDINGS.name}>{props.group.label}</span>
        <span class={FINDINGS.counts}>
          <For each={severityCounts(props.group.items)}>
            {(c) => (
              <span class={cx("inline-flex items-center gap-1", SEVERITY_TEXT[c.severity])} title={dt("count", { severity: severityWord(c.severity), count: c.count })}>
                <Icon name={SEVERITY_ICON[c.severity]} />
                {c.count}
              </span>
            )}
          </For>
        </span>
      </summary>
      <ul class={FINDINGS.rows}>
        <For each={props.group.items}>
          {(f) => (
            <li class={FINDINGS.row} data-severity={f.severity}>
              <SeverityMark severity={f.severity} />
              <span class={FINDINGS.message}>
                {f.message}
                <Show when={f.source}>{(s) => <span class={FINDINGS.source}> · {s()}</span>}</Show>
              </span>
              <Show when={f.location}>
                <button type="button" class={FINDINGS.location} onClick={() => { props.onOpen(f.key, props.group.key); }}>
                  {locationText(f)}
                </button>
              </Show>
            </li>
          )}
        </For>
      </ul>
    </details>
  );
}

/** The icon of the file or folder at `path` (decorative). */
export function FileIcon(props: { path: string; dir?: boolean }) {
  return <Icon name={fileIconOf(props.path, props.dir === true)} />;
}
