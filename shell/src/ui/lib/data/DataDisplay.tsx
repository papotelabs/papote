// The library's key-value list, stat tile, card, findings list and file icon: `ui-kv`, `ui-stat`,
// `ui-card`, `ui-findings` and `ui-file-icon` of the plugin contract (packages/plugin/src/data.ts),
// for plugin views and the shell alike. None keeps state but a findings group's fold; the
// findings list sends only `onOpen`.

import { For, Show, splitProps, type JSX } from "solid-js";
import { fileIconOf, type Finding, type FindingGroup, type Severity, type Tone, type Trend } from "@papote/plugin";
import { Icon } from "../Icon";
import { TONE_TEXT } from "../look";
import { Heading } from "../layout";
import { classes, cx, toneAttr, type Native } from "../native";
import { CARD, FINDINGS, KV, SEVERITY_ICON, SEVERITY_TEXT, STAT, TREND_ICON } from "./dataLook";
import { severityCounts } from "./dataModel";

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
    <div class={STAT.tile} role="group" aria-label={props.label} data-tone={toneAttr(props.tone)}>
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
    </div>
  );
}

/** A card: the head (`title`, `subtitle`, `actions`) over the `children` body; a named region. */
export function Card(props: { title: string; subtitle?: string; icon?: string; level: 2 | 3 | 4 | 5 | 6; actions?: JSX.Element; children?: JSX.Element }) {
  return (
    <section class={CARD.card} aria-label={props.title}>
      <header class={CARD.head}>
        <div class={CARD.titles}>
          <Heading level={props.level}>
            <span class={CARD.title}>
              <Show when={props.icon}>{(name) => <Icon name={name()} />}</Show>
              {props.title}
            </span>
          </Heading>
          <Show when={props.subtitle}>{(s) => <p class={CARD.subtitle}>{s()}</p>}</Show>
        </div>
        <Show when={props.actions}>{(a) => <div class={CARD.actions}>{a()}</div>}</Show>
      </header>
      <div class={CARD.body}>{props.children}</div>
    </section>
  );
}

/** The word of a severity, for the screen reader and the count's title. */
const SEVERITY_WORD: Record<Severity, string> = { error: "Error", warning: "Warning", info: "Information", hint: "Hint" };

function SeverityMark(props: { severity: Severity }) {
  return (
    <span class={cx("inline-flex flex-none", SEVERITY_TEXT[props.severity])} role="img" aria-label={SEVERITY_WORD[props.severity]}>
      <Icon name={SEVERITY_ICON[props.severity]} />
    </span>
  );
}

function locationText(f: Finding): string {
  const at = f.location;
  if (!at) return "";
  return at.line === undefined ? at.path : `${at.path}:${String(at.line)}${at.column === undefined ? "" : `:${String(at.column)}`}`;
}

/**
 * Findings in groups: each group a disclosure (open) headed by its name and the counts of its
 * severities, its rows worst first, each a severity mark, the message, the source and the location
 * as a button that calls `onOpen`. `empty` is the line without a finding.
 */
export function Findings(props: { label: string; groups: readonly FindingGroup[]; empty?: string; onOpen: (key: string, group: string) => void }) {
  return (
    <div class={FINDINGS.list} role="region" aria-label={props.label}>
      <Show when={props.groups.some((g) => g.items.length > 0)} fallback={<Show when={props.empty}>{(e) => <p class="m-0 text-sm text-muted">{e()}</p>}</Show>}>
        <For each={props.groups}>
          {(group) => (
            <details class={FINDINGS.group} open>
              <summary class={FINDINGS.head}>
                <span class={FINDINGS.name}>{group.label}</span>
                <span class={FINDINGS.counts}>
                  <For each={severityCounts(group.items)}>
                    {(c) => (
                      <span class={cx("inline-flex items-center gap-1", SEVERITY_TEXT[c.severity])} title={`${SEVERITY_WORD[c.severity]}: ${String(c.count)}`}>
                        <Icon name={SEVERITY_ICON[c.severity]} />
                        {c.count}
                      </span>
                    )}
                  </For>
                </span>
              </summary>
              <ul class={FINDINGS.rows}>
                <For each={group.items}>
                  {(f) => (
                    <li class={FINDINGS.row} data-severity={f.severity}>
                      <SeverityMark severity={f.severity} />
                      <span class={FINDINGS.message}>
                        {f.message}
                        <Show when={f.source}>{(s) => <span class={FINDINGS.source}> · {s()}</span>}</Show>
                      </span>
                      <Show when={f.location}>
                        <button type="button" class={FINDINGS.location} onClick={() => { props.onOpen(f.key, group.key); }}>
                          {locationText(f)}
                        </button>
                      </Show>
                    </li>
                  )}
                </For>
              </ul>
            </details>
          )}
        </For>
      </Show>
    </div>
  );
}

/** The icon of the file or folder at `path` (decorative). */
export function FileIcon(props: { path: string; dir?: boolean }) {
  return <Icon name={fileIconOf(props.path, props.dir === true)} />;
}
