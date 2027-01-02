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
import { For, Match, Show, Switch, createEffect, createMemo } from "solid-js";
import { INTERFACE_ICON, OUTCOME_LABEL, countOutcome, isGrant, isPlainText, matches, mergeRuns, newestFirst, pluginsSeen, rowMeta, rowText, type ActivityFilter, type OutcomeFilter, type TypeFilter } from "../../state/activity";
import { formatTimeSeconds } from "../../state/format";
import { keptRead, keptStore } from "../../state/kept";
import { fmt } from "../../state/frameMenuStrings";
import { createOlderActivity, mergeNewestFirst } from "../../state/activityPaging";
import { listActivity, messageOf, useActivity } from "../../state/client";
import { activityPluginParam, conversationHref, followLink, navigate, withActivityPlugin } from "../../state/router";
import { activityRetentionHref } from "../settings/ActivityRetention";
import { usePlugins } from "../../state/plugins";
import { Button, IconButton, Segmented, Select } from "../lib";
import { contextMenu, type MenuEntry } from "../lib/contextMenu";
import { cx } from "../lib/native";
import { copyText } from "../lib/textMenu";
import { activityRowEntries } from "./frameMenus";
import { KeptScrollBox } from "./KeptScrollBox";
import { RIGHT_PANE } from "./Layout";
import { Splitter } from "./PanelChrome";
import { anchorToasts } from "./toastAnchor";
import { Icon } from "../lib/Icon";
import { EmptyState } from "../brand/EmptyState";
import { et } from "../../state/emptyStrings";
import { DOCK, DOCK_HEAD, TOOL_LINK } from "../dock/look";
import { BADGE_BAD, LOADING_LINE, NMETA, NOTICE_BAD } from "../look";
import { InvestigateError } from "../InvestigateButton";

/**
 * A row, like the panes' `.srow`; a refusal on the error colour. Off-screen rows are not laid out
 * (the log holds up to 1000); the size is a one-line row's guess.
 */
const ROW = cx(
  "flex flex-wrap items-center gap-x-2 rounded-sm px-2 py-[0.15rem] [content-visibility:auto] [contain-intrinsic-size:auto_1.6rem] hover:bg-bg",
  "data-[outcome=refused]:bg-bad-bg data-[outcome=refused]:hover:bg-bad-bg data-[outcome=refused]:hover:shadow-[inset_0_0_0_1px_var(--bad-border)]",
);

/** The outcome's small glyph at the start of a row: ✓ (muted), ⊘ (red), ! (amber), a key for a grant. */
const MARK = cx(
  "grid block-[1rem] inline-[1rem] flex-none place-items-center text-[0.7rem] font-bold text-muted",
  "data-[outcome=refused]:text-bad-text",
  "data-[outcome=failed]:text-pending-text data-[outcome=revoked]:text-pending-text",
);

const OUTCOME_CHOICES: readonly { value: OutcomeFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "refused", label: "Refused" },
  { value: "failed", label: "Failed" },
  { value: "revoked", label: "Revoked" },
];

const TYPE_CHOICES: readonly { value: TypeFilter; label: string }[] = [
  { value: "all", label: "All types" },
  { value: "plugin", label: "Plugin use" },
  { value: "model", label: "Model" },
  { value: "tool", label: "Tool calls" },
  { value: "request", label: "Requests" },
  { value: "user", label: "Your actions" },
  { value: "event", label: "Events" },
];

const OUTCOME_KEPT = keptStore<OutcomeFilter>("frame.activity.outcome", "all", keptRead.oneOf(OUTCOME_CHOICES.map((c) => c.value)), { scope: "workspace" });
const TYPE_KEPT = keptStore<TypeFilter>("frame.activity.type", "all", keptRead.oneOf(TYPE_CHOICES.map((c) => c.value)), { scope: "workspace" });

export function ActivityPane(props: { slug: string; settings: WorkspaceSettings; onCollapse: () => void }) {
  const topic = useActivity(() => props.slug);
  const plugins = usePlugins(() => props.slug);
  // The plugin filter lives in the address (`?plugin=<id>`), so a reload or a shared link keeps it;
  // a change replaces the entry (it is a filter, not a place: Back leaves the pane, not each choice).
  const plugin = activityPluginParam;
  const setPlugin = (id: string | null) => { navigate(withActivityPlugin(id), { replace: true }); };
  // The outcome and type filters are the workspace's lasting choices: kept per workspace.
  const outcome = () => OUTCOME_KEPT.get(props.slug);
  const setOutcome = (value: OutcomeFilter) => { OUTCOME_KEPT.set(props.slug, value); };
  const type = () => TYPE_KEPT.get(props.slug);
  const setType = (value: TypeFilter) => { TYPE_KEPT.set(props.slug, value); };

  const entries = createMemo((): readonly ActivityEntry[] => topic().data?.entries ?? []);
  const filter = createMemo((): ActivityFilter => ({ plugin: plugin(), outcome: outcome(), type: type() }), undefined, {
    equals: (a, b) => a.plugin === b.plugin && a.outcome === b.outcome && a.type === b.type,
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
    return mergeRuns(extra.length === 0 ? newestFirst(entries()) : mergeNewestFirst(entries(), extra));
  });
  const shown = createMemo(() => {
    const f = filter();
    return sorted().filter((e) => matches(e, f));
  });
  /** The live window is full: only then may the store keep older entries. */
  const windowFull = () => {
    const capacity = topic().data?.capacity ?? 0;
    return capacity > 0 && entries().length >= capacity;
  };
  /** And not after a short page: the log's end, for these filters. */
  const canLoadOlder = () => windowFull() && !older.done();
  const retentionHref = () => activityRetentionHref(props.slug);
  const refused = createMemo(() => countOutcome(sorted(), "refused"));
  const failed = createMemo(() => countOutcome(sorted(), "failed"));
  /** Older entries, not loaded, may add to a count of `value`: the pages loaded did not reach the log's end for it. */
  const moreOf = (value: OutcomeFilter) => windowFull() && !(older.done() && plugin() === null && type() === "all" && (outcome() === "all" || outcome() === value));
  const counted = (n: number, more: boolean) => (more ? fmt("activity.count.more", { count: n }) : String(n));
  /** The count after an outcome's label in the filter: refusals and failures, when any. */
  const countFor = (value: OutcomeFilter) => {
    if (value === "refused") return refused();
    return value === "failed" ? failed() : 0;
  };
  const countText = (value: OutcomeFilter) => {
    const n = countFor(value);
    return n > 0 ? ` ${counted(n, moreOf(value))}` : "";
  };
  /** Every plugin added to the workspace, those the log names, and the one filtered on. */
  const pluginChoices = createMemo(() => {
    const chosen = plugin();
    return pluginsSeen(sorted(), [...Object.keys(plugins().data?.plugins ?? {}), ...(chosen === null ? [] : [chosen])]);
  });
  const nameOf = (id: string): string => plugins().data?.plugins[id]?.name ?? id;
  const filtered = () => plugin() !== null || outcome() !== "all" || type() !== "all";
  // A filter covers the whole log, not the live window alone: its first older page is asked for
  // as it is chosen (the server filters). A failure stays told, with Retry: it is not retried here.
  createEffect(() => {
    if (filtered() && canLoadOlder() && older.status() === "idle" && older.extra().length === 0) older.load();
  });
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
    setType("all");
  };

  return (
    <aside class={cx(DOCK, RIGHT_PANE)} id="pane-activity" aria-label="Activity" data-pane="activity">
      <Splitter />
      <div class={DOCK_HEAD} ref={anchorToasts}>
        <h2>Activity</h2>
        <Show when={refused() > 0}>
          <span class={BADGE_BAD} data-activity-count="refused">{counted(refused(), moreOf("refused"))} refused</span>
        </Show>
        <span class="flex-1" />
        <IconButton icon="arrow-right-to-line" label="Collapse to the bar" class="max-regular:hidden" data-action="collapse-activity" onPress={() => { props.onCollapse(); }} />
      </div>
      <p class="flex-none border-be border-border bg-bg px-4 py-[0.3rem] text-xs text-muted">
        What happened in this workspace: plugins, models, agents' tool calls and requests, your actions and plugin events · the last{" "}
        {props.settings.activityKeepDays} days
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
        <label class="flex min-inline-0 flex-[1_1_8rem] [&_.ui-select]:min-inline-0 [&_.ui-select]:inline-full">
          <span class="sr-only">Type</span>
          <Select
            data-filter="type"
            value={type()}
            options={TYPE_CHOICES.map((c) => ({ value: c.value, label: c.label }))}
            onChange={(v) => { const c = TYPE_CHOICES.find((x) => x.value === v); if (c) setType(c.value); }}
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

      <KeptScrollBox workspace={props.slug} keep="frame.activity.list" class="flex min-block-0 flex-1 flex-col gap-2 overflow-y-auto px-3 pbs-1 pbe-4">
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
          {/* Nothing matches yet, and the older page is on its way or failed: said below, never as "none". */}
          <Match when={shown().length === 0 && older.status() !== "idle"}>{null}</Match>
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
      </KeptScrollBox>
      <Show when={entries().length > 0}>
        <output class={cx(NMETA, "m-0 block flex-none border-bs border-border bg-bg px-4 py-[0.3rem]")}>
          {filtered() ? `${counted(shown().length, canLoadOlder())} of ` : ""}{counted(sorted().length, moreOf("all"))} entries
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
  return error === null ? "Load older" : "Retry";
}

/** ✓, ⊘ or ! for a use; a key for a grant change, neutral whether given or revoked. */
function OutcomeMark(props: { outcome: ActivityOutcome; grant: boolean; icon?: string }) {
  return (
    <span class={MARK} data-outcome={props.outcome} aria-hidden="true">
      <Show when={props.icon !== undefined && props.outcome === "allowed"}>
        <Icon name={props.icon ?? "zap"} class="inline-[0.75rem] block-[0.75rem]" />
      </Show>
      <Show when={props.icon === undefined || props.outcome !== "allowed"}>
        <Show when={!props.grant} fallback={<Icon name="key-round" class="inline-[0.75rem] block-[0.75rem]" />}>
          {outcomeGlyph(props.outcome)}
        </Show>
      </Show>
    </span>
  );
}

function ActivityRow(props: { entry: ActivityEntry; pluginName: string; menu: (entry: ActivityEntry) => MenuEntry[] }) {
  const at = () => new Date(props.entry.at);
  const meta = () => rowMeta(props.entry, props.pluginName);
  const text = () => rowText(props.entry);
  // Plain text, not mono, for a summary written for the person; the target stays mono.
  const summarised = () => isPlainText(props.entry);
  const conversation = () => props.entry.conversation;
  const href = (id: string) => conversationHref(props.entry.workspace, id, props.entry.workspace);
  const prefix = () => [meta().plugin, ...meta().parts].filter((p): p is string => p !== null).join(" · ");
  return (
    <li ref={(el) => { contextMenu(el, () => props.menu(props.entry)); }} class={ROW} data-activity-entry={props.entry.number} data-outcome={props.entry.outcome}>
      <OutcomeMark outcome={props.entry.outcome} grant={isGrant(props.entry)} icon={INTERFACE_ICON[props.entry.interface]} />
      <span class={cx("min-inline-0 flex-[1_1_0] truncate text-xs text-text", !summarised() && "font-mono")} title={text()}>{text()}</span>
      <span class="min-inline-0 max-inline-[55%] flex-[0_1_auto] truncate text-[0.7rem] text-muted" data-activity-meta="" title={[prefix(), meta().detail].filter((p) => p !== "").join(" · ")}>
        {prefix()}
        <Show when={meta().detail !== "" && !meta().warn}>
          <span data-activity-detail="info"> · {meta().detail}</span>
        </Show>
      </span>
      <Show when={conversation()}>
        {(id) => (
          <a
            class="flex-none text-[0.7rem] text-muted no-underline hover:underline"
            href={href(id())}
            data-action="activity-open-conversation"
            title="Open the conversation"
            onClick={(e) => { followLink(e, href(id())); }}
          >
            Conversation
          </a>
        )}
      </Show>
      <time class="flex-none text-[0.7rem] whitespace-nowrap text-muted tabular-nums" datetime={at().toISOString()} title={at().toLocaleString()}>
        {formatTimeSeconds(props.entry.at)}
      </time>
      <Show when={!isGrant(props.entry)}><span class="sr-only">{OUTCOME_LABEL[props.entry.outcome]}</span></Show>
      {/* Why it was refused or failed, whole, on lines of its own: a cut reason hides what to fix. */}
      <Show when={meta().warn && meta().detail !== ""}>
        <span class="basis-full ps-6 text-[0.7rem] [overflow-wrap:anywhere] text-bad-text" data-activity-detail="warn">{meta().detail}</span>
      </Show>
    </li>
  );
}
