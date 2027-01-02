// The bell's dropdown body (mockup generic/notifications.html, "The bell open" and "The bell
// empty"): the filter chips (All, Unread, Needs you) and a workspace filter, the entries by day
// with their headings staying on top while it scrolls, one row per conversation and day, older
// pages on demand, and the empty, loading and error states.

import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import { ALL_WORKSPACES, NO_WORKSPACE, bellGroups, chipCounts, filterEntries, type BellFilter } from "../../state/bellRows";
import { workspaces } from "../../state/client";
import { nt } from "../../state/notificationStrings";
import { bell, notificationClock } from "../../state/notifications";
import { Loader } from "../brand/Loader";
import { Button, Chip, Glyph, Picker, type Choice } from "../lib";
import { cx } from "../lib/native";
import { FORM_ERROR } from "../look";
import { InvestigateError } from "../InvestigateButton";
import { BellEntry } from "./BellEntry";
import { POP_CHIPS, POP_DAY, POP_EMPTY, POP_EMPTY_ICO, POP_MORE, POP_WS } from "./bellLook";

export interface BellListProps {
  filter: BellFilter;
  onFilter: (f: BellFilter) => void;
  workspace: string;
  onWorkspace: (ws: string) => void;
  /** An entry was opened: the dropdown closes. */
  onDone: () => void;
}

/**
 * The rows' open folds, by row key: the rows are drawn anew when an entry comes or goes. Kept while
 * the app runs, so closing the bell and opening it again finds them as left; not in storage, where
 * a row's key could name a secret conversation.
 */
const [folds, setFolds] = createSignal<ReadonlySet<string>>(new Set());

export function BellList(props: BellListProps) {
  const shown = createMemo(() => filterEntries(bell.state.entries, props.filter, props.workspace));
  const groups = createMemo(() => bellGroups(shown(), notificationClock()));
  const setFold = (key: string, open: boolean) => {
    const next = new Set(folds());
    if (open) next.add(key);
    else next.delete(key);
    setFolds(next);
  };
  const wsOptions = createMemo((): Choice[] => [
    { value: ALL_WORKSPACES, label: nt("bell.ws.all") },
    ...workspaces.list.map((w) => ({ value: w.slug, label: w.name })),
    { value: NO_WORKSPACE, label: nt("bell.ws.none") },
  ]);
  // Each chip counts what it lists in the chosen workspace, of the entries loaded: "+" while older ones are not.
  const counts = createMemo(() => chipCounts(bell.state.entries, props.workspace));
  const count = (f: BellFilter) => (bell.state.more ? nt("bell.count.more", { count: counts()[f] }) : counts()[f]);
  const dayLabel = (day: string) => {
    if (day === "today") return nt("bell.today");
    return day === "yesterday" ? nt("bell.yesterday") : day;
  };
  return (
    <>
      <fieldset class={cx(POP_CHIPS, "m-0 min-inline-0 border-0 p-0")} aria-label={nt("bell.title")}>
        <Chip selected={props.filter === "all"} onPress={() => { props.onFilter("all"); }} data-filter="all">{nt("bell.chip.allCount", { count: count("all") })}</Chip>
        <Chip selected={props.filter === "unread"} onPress={() => { props.onFilter("unread"); }} data-filter="unread">
          {nt("bell.chip.unread", { count: count("unread") })}
        </Chip>
        <Chip selected={props.filter === "needs-you"} onPress={() => { props.onFilter("needs-you"); }} data-filter="needs-you">
          {nt("bell.chip.needs", { count: count("needs-you") })}
        </Chip>
        <Picker
          class={POP_WS}
          label={nt("bell.ws")}
          data-filter="workspace"
          value={props.workspace}
          options={wsOptions()}
          onChange={props.onWorkspace}
        />
      </fieldset>
      <Switch>
        <Match when={bell.state.status === "loading" || bell.state.status === "idle"}>
          <output class="flex items-center gap-2 p-4 text-sm text-muted"><Loader size={16} decorative /> {nt("bell.loading")}</output>
        </Match>
        <Match when={bell.state.status === "error"}>
          <div class="flex flex-col items-start gap-2 p-4" role="alert">
            <p class={FORM_ERROR}>{nt("bell.error", { error: bell.state.error ?? "" })}</p>
            <span class="flex flex-wrap items-center gap-2">
              <Button onPress={() => void bell.load()}>{nt("bell.retry")}</Button>
              <InvestigateError surface="bell" area="Bell list" message={nt("bell.error", { error: bell.state.error ?? "" })} />
            </span>
          </div>
        </Match>
        <Match when={groups().length === 0 && !bell.state.more}>
          <div class={POP_EMPTY} data-bell-empty="">
            <span class={POP_EMPTY_ICO}><Glyph name="bell" /></span>
            <Show
              when={bell.state.entries.length === 0}
              fallback={<p>{nt("bell.empty.filter")}</p>}
            >
              <b>{nt("bell.empty.title")}</b>
              <p>{nt("bell.empty.text")}</p>
              <span class="text-xs">{nt("bell.empty.keep")}</span>
            </Show>
          </div>
        </Match>
        <Match when={true}>
          <For each={groups()}>
            {(g) => (
              <section aria-label={dayLabel(g.day)}>
                <h4 class={POP_DAY}>{dayLabel(g.day)}</h4>
                <For each={g.rows}>
                  {(row) => (
                    <BellEntry
                      entry={row.entry}
                      earlier={row.earlier}
                      open={folds().has(row.key)}
                      onFold={(open) => { setFold(row.key, open); }}
                      onDone={props.onDone}
                    />
                  )}
                </For>
              </section>
            )}
          </For>
        </Match>
      </Switch>
      <Show when={bell.state.status === "ready" && bell.state.error}>
        {(e) => <><p class={cx(FORM_ERROR, "px-4 py-2")} role="alert">{e()}</p><InvestigateError class="inline-flex flex-wrap items-center gap-2 px-4 pbe-2" surface="bell" area="Bell list: older entries" message={e()} /></>}
      </Show>
      <Show when={bell.state.status === "ready" && bell.state.more}>
        <div class={POP_MORE}>
          <Button disabled={bell.state.loadingMore} data-action="bell-older" onPress={() => void bell.loadMore()}>
            {bell.state.loadingMore ? nt("bell.loadingOlder") : nt("bell.older")}
          </Button>
        </div>
      </Show>
    </>
  );
}
