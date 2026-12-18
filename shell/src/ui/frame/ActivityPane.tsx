// The Activity pane of the right toolbar: what this workspace's plugins reached through the
// sandbox (network, programs, secrets, the proxy, files), newest first, live, with the plugin
// and outcome filters. Shown in place of the conversations (`?rpane=activity`), which stay mounted.
//
// Rows are keyed by the entry's store object (<For>), so a patch adds one row (and drops the one
// the ring overwrote) instead of drawing the list again; `content-visibility` skips laying out
// rows off screen (frontend performance principle 12; the live window holds at most 1000).
// "Load older" pages past that window with `activity.list` (state/activityPaging.ts). A row's
// right-click menu copies its target or reason and sets the pane's filters (frameMenus.ts).

import type { ActivityEntry } from "@bindings/ActivityEntry";
import type { ActivityOutcome } from "@bindings/ActivityOutcome";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import { OUTCOME_LABEL, countOutcome, formatAt, grantText, isGrant, matches, metaParts, newestFirst, pluginsSeen, type OutcomeFilter } from "../../state/activity";
import { createOlderActivity, mergeNewestFirst } from "../../state/activityPaging";
import { listActivity, messageOf, useActivity } from "../../state/client";
import { activityPluginParam, followLink, navigate, withActivityPlugin } from "../../state/router";
import { activityRetentionHref } from "../settings/ActivityRetention";
import { usePlugins } from "../../state/plugins";
import { Button, IconButton, Segmented, Select } from "../lib";
import { contextMenu, type MenuEntry } from "../lib/contextMenu";
import { cx } from "../lib/native";
import { copyText } from "../lib/textMenu";
import { activityRowEntries } from "./frameMenus";
import { RIGHT_PANE } from "./Layout";
import { Icon } from "../lib/Icon";
import { EmptyState } from "../brand/EmptyState";
import { et } from "../../state/emptyStrings";
import { DOCK, DOCK_HEAD, TOOL_LINK } from "../dock/look";
import { BADGE, BADGE_BAD, LOADING_LINE, NMAIN, NMETA, NOTICE_BAD } from "../look";
import { InvestigateError } from "../InvestigateButton";

/**
 * A row, like the panes' `.srow`; a refusal on the error colour. Off-screen rows are not laid out
 * (the log holds up to 1000); the size is a one-line row's guess.
 */
const ROW = cx(
  "flex items-start gap-2 rounded-sm px-2 py-[0.45rem] [content-visibility:auto] [contain-intrinsic-size:auto_3.2rem] hover:bg-bg",
  "data-[outcome=refused]:bg-bad-bg data-[outcome=refused]:hover:bg-bad-bg data-[outcome=refused]:hover:shadow-[inset_0_0_0_1px_var(--bad-border)]",
);

/** The outcome's mark at the start of a row: ✓, ⊘ or !. */
const MARK = cx(
  "mbs-px grid block-[1.3rem] inline-[1.3rem] flex-none place-items-center rounded-pill bg-surface-2 text-[0.7rem] font-extrabold text-ok-text",
  "data-[outcome=refused]:bg-bad-border data-[outcome=refused]:text-white",
  "data-[outcome=failed]:border data-[outcome=failed]:border-pending-border data-[outcome=failed]:bg-pending-bg data-[outcome=failed]:text-pending-text",
);

const OUTCOME_CHOICES: readonly { value: OutcomeFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "refused", label: "Refused" },
  { value: "failed", label: "Failed" },
  { value: "revoked", label: "Revoked" },
];

export function ActivityPane(props: { slug: string; settings: WorkspaceSettings; onCollapse: () => void }) {
  const topic = useActivity(() => props.slug);
  const plugins = usePlugins(() => props.slug);
  // The plugin filter lives in the address (`?plugin=<id>`), so a reload or a shared link keeps it;
  // a change replaces the entry (it is a filter, not a place: Back leaves the pane, not each choice).
  const plugin = activityPluginParam;
  const setPlugin = (id: string | null) => { navigate(withActivityPlugin(id), { replace: true }); };
  const [outcome, setOutcome] = createSignal<OutcomeFilter>("all");

  const entries = createMemo((): readonly ActivityEntry[] => topic().data?.entries ?? []);
  const filter = createMemo(() => ({ plugin: plugin(), outcome: outcome() }), undefined, {
    equals: (a, b) => a.plugin === b.plugin && a.outcome === b.outcome,
  });
  const older = createOlderActivity({
    slug: () => props.slug,
    filter,
    live: entries,
    request: listActivity,
    messageOf,
  });
  /** The live window, then what left it and the older pages, newest first, each entry once. */
  const sorted = createMemo(() => {
    const extra = older.extra();
    return extra.length === 0 ? newestFirst(entries()) : mergeNewestFirst(entries(), extra);
  });
  const shown = createMemo(() => {
    const f = filter();
    return sorted().filter((e) => matches(e, f));
  });
  /** Older entries may be kept only once the live window is full; and not after a short page. */
  const canLoadOlder = () => {
    const capacity = topic().data?.capacity ?? 0;
    return capacity > 0 && entries().length >= capacity && !older.done();
  };
  const retentionHref = () => activityRetentionHref(props.slug);
  const refused = createMemo(() => countOutcome(entries(), "refused"));
  const failed = createMemo(() => countOutcome(entries(), "failed"));
  /** The count after an outcome's label in the filter: refusals and failures, when any. */
  const countFor = (value: OutcomeFilter) => {
    if (value === "refused") return refused();
    return value === "failed" ? failed() : 0;
  };
  const countText = (value: OutcomeFilter) => {
    const n = countFor(value);
    return n > 0 ? ` ${n}` : "";
  };
  /** The plugins in the log, and the one filtered on even once its entries are gone. */
  const pluginChoices = createMemo(() => {
    const seen = pluginsSeen(entries());
    const chosen = plugin();
    return chosen !== null && !seen.includes(chosen) ? [...seen, chosen].sort((a, b) => a.localeCompare(b)) : seen;
  });
  const nameOf = (id: string): string => plugins().data?.plugins[id]?.name ?? id;
  const filtered = () => plugin() !== null || outcome() !== "all";
  /** A row's right-click menu: copy its target or reason | Filter ▸, the pane's own filters. */
  const rowMenu = (entry: ActivityEntry) =>
    activityRowEntries(entry, { outcome: outcome(), plugin: plugin(), plugins: pluginChoices().map((id) => ({ id, name: nameOf(id) })) }, {
      copy: (t) => { void copyText(t); },
      setOutcome,
      setPlugin,
    });
  const clearFilters = () => {
    setPlugin(null);
    setOutcome("all");
  };

  return (
    <aside class={cx(DOCK, RIGHT_PANE)} id="pane-activity" aria-label="Activity" data-pane="activity">
      <div class={DOCK_HEAD}>
        <h2>Activity</h2>
        <Show when={refused() > 0}>
          <span class={BADGE_BAD} data-activity-count="refused">{refused()} refused</span>
        </Show>
        <span class="flex-1" />
        <IconButton icon="arrow-right-to-line" label="Collapse to the bar" class="max-regular:hidden" data-action="collapse-activity" onPress={() => { props.onCollapse(); }} />
      </div>
      <p class="flex-none border-be border-border bg-bg px-4 py-[0.3rem] text-xs text-muted">
        What this workspace's plugins reached: network, programs, secrets, files · the last {props.settings.activityKeepDays}{" "}
        days
      </p>

      <fieldset class="flex flex-none flex-wrap items-center gap-2 border-be border-border px-3 py-2 m-0 min-inline-0" aria-label="Filter the activity">
        <label class="flex min-inline-0 flex-[1_1_9rem] [&_.ui-select]:min-inline-0 [&_.ui-select]:inline-full">
          <span class="sr-only">Plugin</span>
          <Select
            data-filter="plugin"
            value={plugin() ?? ""}
            options={[{ value: "", label: "All plugins" }, ...pluginChoices().map((id) => ({ value: id, label: nameOf(id) }))]}
            onChange={(v) => { setPlugin(v === "" ? null : v); }}
          />
        </label>
        <Segmented
          label="Outcome"
          data-filter="outcome"
          value={outcome()}
          options={OUTCOME_CHOICES.map((c) => ({ value: c.value, label: c.label + countText(c.value) }))}
          onChange={(v) => { const c = OUTCOME_CHOICES.find((x) => x.value === v); if (c) setOutcome(c.value); }}
        />
      </fieldset>

      <div class="flex min-block-0 flex-1 flex-col gap-2 overflow-y-auto px-3 pbs-1 pbe-4">
        <Switch>
          <Match when={topic().status === "error"}>
            <div class={NOTICE_BAD} role="alert" data-view-error="activity">
              The activity could not be loaded: {topic().error ?? "unknown error"}.
            </div>
            <InvestigateError surface="workspace" area="Activity pane" message={`The activity could not be loaded: ${topic().error ?? "unknown error"}.`} />
          </Match>
          <Match when={topic().status === "loading"}>
            <output class={cx(LOADING_LINE, "block")}>Loading the activity…</output>
          </Match>
          <Match when={entries().length === 0}>
            <EmptyState figure="swan" area="pane" title={et("activity.empty")} wide name="activity-log">
                Each use of the network, a program, a secret or a file by this workspace's plugins shows here, refusals
                included. It is kept for {props.settings.activityKeepDays} days, up to{" "}
                {props.settings.activityMaxEntries.toLocaleString("en-US")} entries (
                <a
                  class={TOOL_LINK}
                  href={retentionHref()}
                  data-action="activity-retention-settings"
                  onClick={(e) => { followLink(e, retentionHref()); }}
                >
                  Settings › This workspace
                </a>); the newest 1000 show here, and older ones load on demand.
            </EmptyState>
          </Match>
          <Match when={shown().length === 0}>
            <EmptyState
              figure="fish"
              area="pane"
              title={et("activity.filtered")}
              actions={<Button size="large" data-action="clear-activity-filters" onPress={clearFilters}>{et("activity.showAll")}</Button>}
              name="activity-filter"
            />
          </Match>
          <Match when={true}>
            <ol class="m-0 flex list-none flex-col gap-px p-0" aria-label={filtered() ? "Activity, filtered, newest first" : "Activity, newest first"}>
              <For each={shown()}>{(entry) => <ActivityRow entry={entry} pluginName={nameOf(entry.plugin)} menu={rowMenu} />}</For>
            </ol>
          </Match>
        </Switch>
        <Show when={topic().status === "ready" && entries().length > 0}>
          <LoadOlder
            canLoad={canLoadOlder()}
            loading={older.status() === "loading"}
            error={older.error()}
            reachedEnd={older.done()}
            onLoad={older.load}
          />
        </Show>
      </div>
      <Show when={entries().length > 0}>
        <output class={cx(NMETA, "m-0 block flex-none border-bs border-border bg-bg px-4 py-[0.3rem]")}>
          {filtered() ? `${shown().length} of ${sorted().length} entries` : `${sorted().length} entries`}
        </output>
      </Show>
    </aside>
  );
}

/** The end of the list: "Load older", its progress or error, or that nothing older is kept. */
function LoadOlder(props: {
  canLoad: boolean;
  loading: boolean;
  error: string | null;
  reachedEnd: boolean;
  onLoad: () => void;
}) {
  return (
    <div class="flex flex-col items-center gap-2 px-1 py-3 empty:hidden [&_p]:m-0 [&_p]:text-center" data-activity-older="">
      <Show when={props.error}>
        {(m) => <><p class="text-xs text-bad-text" role="alert">Older entries could not be loaded: {m()}</p><InvestigateError surface="workspace" area="Activity pane: older entries" message={`Older entries could not be loaded: ${m()}`} /></>}
      </Show>
      <Show when={props.canLoad}>
        <Button
          data-action="load-older-activity"
          disabled={props.loading}
          onPress={() => { props.onLoad(); }}
        >
          {loadOlderLabel(props.loading, props.error)}
        </Button>
      </Show>
      <Show when={props.reachedEnd}>
        <output class={cx(NMETA, "block")}>No older entries are kept.</output>
      </Show>
    </div>
  );
}

const OUTCOME_GLYPH: Readonly<Record<string, string>> = { allowed: "✓", refused: "⊘" };

/** ✓ allowed, ⊘ refused, ! anything else. */
function outcomeGlyph(outcome: string): string {
  return Object.hasOwn(OUTCOME_GLYPH, outcome) ? OUTCOME_GLYPH[outcome] ?? "!" : "!";
}

/** The older-entries button's words: its load under way, or its last failure. */
function loadOlderLabel(loading: boolean, error: string | null): string {
  if (loading) return "Loading…";
  return error === null ? "Load older" : "Try again";
}

/** ✓, ⊘ or ! for a use; a key for a grant change, neutral whether given or revoked. */
function OutcomeMark(props: { outcome: ActivityOutcome; grant: boolean }) {
  return (
    <span class={MARK} data-outcome={props.outcome} aria-hidden="true">
      <Show when={!props.grant} fallback={<Icon name="key-round" class="inline-[0.8rem] block-[0.8rem]" />}>
        {outcomeGlyph(props.outcome)}
      </Show>
    </span>
  );
}

function ActivityRow(props: { entry: ActivityEntry; pluginName: string; menu: (entry: ActivityEntry) => MenuEntry[] }) {
  const at = () => new Date(props.entry.at);
  return (
    <li ref={(el) => { contextMenu(el, () => props.menu(props.entry)); }} class={ROW} data-activity-entry={props.entry.number} data-outcome={props.entry.outcome}>
      <OutcomeMark outcome={props.entry.outcome} grant={isGrant(props.entry)} />
      <div class={NMAIN}>
        <div class="flex min-inline-0 items-baseline gap-2">
          <span class="line-clamp-2 min-inline-0 flex-1 font-mono text-xs text-text [overflow-wrap:anywhere]" title={props.entry.target}>
            {isGrant(props.entry) ? grantText(props.entry) : props.entry.target}
          </span>
          <time class="flex-none text-xs whitespace-nowrap text-muted tabular-nums" datetime={at().toISOString()} title={at().toLocaleString()}>
            {formatAt(props.entry.at)}
          </time>
        </div>
        <span class={NMETA}>
          <b class="font-semibold text-text-2">{props.pluginName}</b>
          <For each={metaParts(props.entry)}>{(part) => <> · {part}</>}</For>
        </span>
        <Show when={isGrant(props.entry) ? undefined : props.entry.reason}>
          {(reason) => <span class="text-xs text-bad-text [overflow-wrap:anywhere]">{reason()}</span>}
        </Show>
      </div>
      <Show
        when={props.entry.outcome !== "allowed" && !isGrant(props.entry)}
        fallback={<Show when={!isGrant(props.entry)}><span class="sr-only">{OUTCOME_LABEL.allowed}</span></Show>}
      >
        <span class={cx(props.entry.outcome === "refused" ? BADGE_BAD : BADGE, "flex-none self-center")}>
          {OUTCOME_LABEL[props.entry.outcome]}
        </span>
      </Show>
    </li>
  );
}
