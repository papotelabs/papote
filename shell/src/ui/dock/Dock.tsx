// The conversations panel: the list, the start form, or one conversation (from `?c`). The same
// panel in a workspace (its conversations) and on Home (every conversation, grouped by
// workspace, those outside any first: wiki App shell and workspace, The panel).

import { cx } from "../lib/native";
import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import { Match, Show, Switch, createEffect, createMemo, createSignal, on } from "solid-js";
import { OUTSIDE_LABEL, type ConversationGroup } from "../../state/conversationGroups";
import { filterByStates, filterByTags, listFilterOf, searchGroups, stateCounts, tagOptions } from "../../state/conversationFilter";
import { createStableGroups } from "../../state/stableGroups";
import { clt, listFootText, resultText } from "../../state/conversationListStrings";
import { CONVERSATION_SORTS, chooseConversationSort, conversationOrders, conversationSort, moveConversations, shownGroups } from "../../state/conversationOrder";
import { agentsOf, loadWorkspaceAgents } from "../../state/choices";
import { ancestorsOf, foldedConversations, needsYouBelow, nestConversations, pruneConversationFolds, setConversationFold, treePlaces, unfoldConversations, type TreePlace } from "../../state/conversationTree";
import type { ReorderTarget, SortState } from "../lib/listOrder";
import { agentLabel } from "../../state/pame";
import { loadLevelNames } from "../../state/levels";
import { setPhoneConvo, setStartingNew, startingNew } from "../../state/layout";
import { withoutSecret } from "../../state/secretConversation";
import { conversationHref, conversationParam, conversationsHref, followLink, navigate } from "../../state/router";
import { WorkspaceAvatar } from "../brand/Avatar";
import { avatarOfWorkspace } from "../../state/workspaceAvatars";
import { EmptyState } from "../brand/EmptyState";
import { et } from "../../state/emptyStrings";
import { cutName } from "../../state/textCut";
import { ConversationRow } from "./ConversationRow";
import { ConversationView } from "./ConversationView";
import { createRowMenu } from "./RowMenu";
import { StartForm } from "./StartForm";
import { ListTools, SearchToggle, TagFilter } from "./ListTools";
import { createListSearch } from "./listSearch";
import { Button, ButtonLink, SelectList, SortMenu } from "../lib";
import { Icon } from "../lib/Icon";
import { KeptScopeContext, type KeptElementScope } from "../lib/useKept";
import * as LL from "./listLook";
import * as L from "./look";
import { contextMenu } from "../lib/contextMenu";
import { anchorToasts } from "../frame/toastAnchor";
import { emptyListEntries } from "./dockMenus";
import { LOADING_LINE, WS_ICO_NONE_SM } from "../look";
import { NewButton } from "../prepared/NewButton";

/** What the panel lists: groups, and whether they could be loaded. */
export interface ListSource {
  status: "loading" | "ready" | "error";
  error: string | null;
  groups: ConversationGroup[];
}

/**
 * `workspace` is the frame's (null on Home). Home's full view, `/conversations`, does not use the
 * panel: its list is in the right column and the conversation in the page (FullConversation.tsx).
 */
export function Dock(props: { workspace: Workspace | null; list: ListSource }) {
  const open = conversationParam;
  const frame = () => props.workspace?.slug ?? null;
  // Each place keeps its form open or closed (layout.ts), across a tab switch and a reload.
  const starting = () => startingNew(frame());
  const setStarting = (value: boolean) => { setStartingNew(value, frame()); };
  // Opening a conversation (a link, a row, Start, Ask) shows it, on a phone too.
  createEffect(on(open, (id) => { if (id !== null) setPhoneConvo(true); }));
  return (
    <Switch>
      <Match when={open()}>
        {(id) => <ConversationView id={id()} frame={props.workspace} full={false} />}
      </Match>
      <Match when={starting()}>
        <StartForm
          frame={frame()}
          onCancel={() => { setStarting(false); }}
          onStarted={() => { setStarting(false); }}
        />
      </Match>
      <Match when={true}>
        <ConversationList
          list={props.list}
          frame={frame()}
          label={props.workspace ? `Conversations of ${props.workspace.name}` : "Conversations, by workspace"}
          workspaceName={props.workspace?.name ?? null}
          onNew={() => { setStarting(true); }}
        />
      </Match>
    </Switch>
  );
}

/** The state chip lives in StateChip.tsx; the palette's rows and tests still find it here. */
export { StateChip } from "./StateChip";

/** A group's mark: the dashed square of "no workspace", or the workspace's avatar, drawn at 20 px. */
export function WorkspaceMark(props: { slug: string | null }) {
  return (
    <Show when={props.slug} fallback={<span class={WS_ICO_NONE_SM} aria-hidden="true" />}>
      {(slug) => <WorkspaceAvatar slug={slug()} avatar={avatarOfWorkspace(slug())} size={20} class="align-[-0.2em]" />}
    </Show>
  );
}

/**
 * The list view: the conversations grouped by workspace on Home, flat in a workspace. `frame` is
 * the panel's workspace (null on Home); `full` is Home's full view, `/conversations`, which has no
 * link to itself. Both are searched and filtered (ListTools.tsx), each place with its own filter
 * (state/conversationFilter.ts). A plain click or Enter opens a row; Ctrl, Cmd or Shift clicks,
 * Space and the arrows select (SelectList). A row's right-click, Menu key or Shift+F10 opens its
 * menu (RowMenu.tsx), which acts on every selected row when the row is one of two or more.
 */
export function ConversationList(props: {
  list: ListSource;
  frame: string | null;
  label: string;
  /** The panel's workspace's name, for the empty list's title; null on Home. */
  workspaceName: string | null;
  full?: boolean;
  onNew: () => void;
}) {
  const all = createMemo(() => props.list.groups.flatMap((g) => g.rows));
  const done = createMemo(() => all().filter((c) => c.state === "done").length);
  const ended = createMemo(() => all().filter((c) => c.state === "ended").length);
  /** The selected rows' ids: the row menu's bulk items act on them and clear them. */
  const [selected, setSelected] = createSignal<string[]>([]);
  /** This place's search and filters: Home's, or the workspace's own. */
  const filter = createMemo(() => listFilterOf(props.frame));
  const listScope = (): KeptElementScope | null => (props.frame === null ? null : { scope: "workspace", id: props.frame });
  const filtering = () => filter().filtered();
  // Only a tag a conversation that is not secret carries is written when picked (conversationFilter.ts).
  createEffect(() => { filter().allowTags(new Set(withoutSecret(all()).flatMap((c) => c.tags))); });
  /** Its search field, shown by the header's magnifying glass (listSearch.ts). */
  const search = createListSearch(filter);
  const searched = createMemo(() =>
    searchGroups(props.list.groups, filter().appliedQuery(), (agent, workspace) => agentLabel(agent, agentsOf(workspace))),
  );
  const searchedCount = createMemo(() => searched().reduce((n, g) => n + g.rows.length, 0));
  /** What the search and the tags picked keep: the state chips count these, so each says what pressing it shows. */
  const tagged = createMemo(() => filterByTags(searched(), filter().tags()));
  const counts = createMemo(() => stateCounts(tagged().flatMap((g) => g.rows)));
  const visible = createMemo(() => filterByStates(tagged(), filter().states()));
  const shownCount = createMemo(() => visible().reduce((n, g) => n + g.rows.length, 0));
  /** The tags to pick among, each with how many of the rows shown carry it. */
  const tags = createMemo(() => tagOptions(all(), visible().flatMap((g) => g.rows), filter().tags()));
  /** The groups in the order drawn: the person's own when no sort is in force (SelectList sorts otherwise). */
  const groups = createStableGroups(() => shownGroups(visible(), conversationSort(), conversationOrders()));
  /** Each row's depth and children in its group's tree (conversations nest under the one that started or prepared them). */
  const places = createMemo(() => {
    const out = new Map<string, TreePlace>();
    for (const g of visible()) for (const [id, place] of treePlaces(g.rows)) out.set(id, place);
    return out;
  });
  /** How many rows below each need an answer, which a folded parent's toggle warns of. */
  const needsBelow = createMemo(() => {
    const out = new Map<string, number>();
    for (const g of visible()) for (const [id, count] of needsYouBelow(g.rows)) out.set(id, count);
    return out;
  });
  const parents = createMemo(() => new Map(all().map((c) => [c.id, c])));
  /** Rows are drawn (not an error, loading or an empty list): the head's sort has a list to sort. */
  const listed = () => props.list.status !== "error" && shownCount() > 0;
  /** The head's sort menu (SelectList draws none, `sortMenu="none"`), with words or as an icon. */
  const sortMenu = {
    options: CONVERSATION_SORTS,
    get sort() { return conversationSort(); },
    onChange: (next: SortState | null) => { chooseConversationSort(next, props.list.groups); },
    controls: "cv-rows",
    manualOrder: true,
  };
  const arrange = (rows: readonly Conversation[]) => nestConversations(rows, foldedConversations());
  // A row the search, a chip or a tag hides leaves the selection, so the row menu never acts on it unseen.
  createEffect(on([() => filter().appliedQuery(), () => filter().states(), () => filter().tags()], () => { setSelected([]); }, { defer: true }));
  // So does a row a fold hides (or one gone from the list).
  const shownIds = createMemo(() => new Set(groups().flatMap((g) => arrange(g.rows).map((c) => c.id))));
  createEffect(on(shownIds, (ids) => {
    const now = selected();
    const kept = now.filter((id) => ids.has(id));
    if (kept.length !== now.length) setSelected(kept);
  }, { defer: true }));
  // Folds of closed or unknown conversations go; the open conversation, and a child newly started
  // under it, are never hidden by a fold.
  const allPlaces = createMemo(() => treePlaces(all()));
  const ancestorsOfOpen = createMemo(() => {
    const id = conversationParam();
    return id === null ? [] : ancestorsOf(allPlaces(), id);
  });
  createEffect(on(() => new Set(all().map((c) => c.id)), (ids) => { if (props.list.status === "ready") pruneConversationFolds(ids); }));
  createEffect(on([conversationParam, () => ancestorsOfOpen().join("\n")], () => { unfoldConversations(ancestorsOfOpen()); }));
  let seen = new Set<string>();
  createEffect(() => {
    const open = conversationParam();
    const places = allPlaces();
    const fresh = [...places.keys()].filter((id) => !seen.has(id));
    if (seen.size > 0 && open !== null) {
      for (const id of fresh) {
        const above = ancestorsOf(places, id);
        if (above.includes(open)) unfoldConversations(above);
      }
    }
    seen = new Set(places.keys());
  });
  /** ArrowRight unfolds a folded parent, ArrowLeft folds an open one, else goes to the parent row. */
  const onExpand = (c: Conversation, action: "expand" | "collapse"): string | undefined => {
    const place = places().get(c.id);
    const isFolded = foldedConversations().has(c.id);
    const parent = place?.parent;
    if (action === "expand") {
      if (!place || place.children === 0 || !isFolded) return undefined;
      setConversationFold(c.id, false);
      return c.id;
    }
    if (place && place.children > 0 && !isFolded) {
      setConversationFold(c.id, true);
      return c.id;
    }
    return parent;
  };
  /** A move computed over the top-level rows, as the list's own order holds the rest: the index there. */
  const reorder = (keys: string[], to: ReorderTarget) => {
    const rows = groups()[to.group]?.rows.map((c) => c.id) ?? [];
    const rest = rows.filter((id) => !keys.includes(id));
    const index = to.before === null ? rest.length : Math.max(0, rest.indexOf(to.before));
    moveConversations(groups(), keys, { ...to, index });
  };
  let section: HTMLElement | undefined;
  const focusList = () => { section?.querySelector<HTMLElement>('#cv-rows [data-key][tabindex="0"]')?.focus(); };
  // The rows name each conversation's approval level and agent: the person's own levels need their
  // names, a plugin's agent its label. Each in its own workspace (a list on Home mixes them); the
  // agents once a workspace, as the list is mounted (one call each, deduplicated by choices.ts).
  const agentsAsked = new Set<string>();
  createEffect(() => {
    for (const ws of new Set(all().map((c) => c.workspace))) {
      void loadLevelNames(ws);
      if (ws !== null && !agentsAsked.has(ws)) { agentsAsked.add(ws); loadWorkspaceAgents(ws); }
    }
  });
  const menu = createRowMenu({ conversations: all, frame: () => props.frame, full: () => props.full === true, selected, setSelected });
  return (
    <section ref={section} class={L.CV} id={props.full ? "conversations-full" : "cv-list"} aria-label="Conversations list">
      <div class={cx(L.DOCK_HEAD, LL.LIST_HEAD)} ref={anchorToasts}>
        <Show when={props.full} fallback={<h2>Conversations</h2>}><h1 class={L.DOCK_H1}>Conversations</h1></Show>
        {/* The sort follows the title from 22rem; under it, an icon button after the tag picker's (listLook.ts). */}
        <Show when={listed()}>
          <span class={LL.HEAD_WIDE}><SortMenu {...sortMenu} /></span>
        </Show>
        <span class="flex-1" />
        <Show when={all().length > 0}>
          <span class={LL.HEAD_NARROW}>
            <TagFilter filter={filter()} tags={tags()} icon />
            <Show when={listed()}><SortMenu {...sortMenu} iconOnly /></Show>
          </span>
          <SearchToggle search={search} />
        </Show>
        <NewButton workspace={props.frame} onNew={() => { props.onNew(); }} />
      </div>
      <Show when={all().length > 0}>
        <ListTools filter={filter()} search={search} counts={counts()} tags={tags()} shown={shownCount()} total={all().length} onFocusList={focusList} />
        <output class="sr-only" data-part="conversation-results">{filtering() ? resultText(shownCount(), all().length) : ""}</output>
      </Show>
      <Switch>
        <Match when={props.list.status === "error"}>
          <EmptyState figure="slip" area="pane" title={et("conversations.error")} role="alert" name="conversations-error">
            {props.list.error ?? "unknown error"}
          </EmptyState>
        </Match>
        <Match when={props.list.status === "loading" && all().length === 0}>
          <output class={cx(LOADING_LINE, "block")}>Loading the conversations…</output>
        </Match>
        <Match when={all().length === 0}>
          {/* A right-click on the empty list offers New conversation, as its button. */}
          <div class="contents" ref={(el) => { contextMenu(el, () => emptyListEntries(() => { props.onNew(); })); }}>
            <EmptyState
              figure="cat"
              area="pane"
              title={props.workspaceName === null ? et("conversations.title") : et("conversations.titleIn", { name: cutName(props.workspaceName) })}
              actions={<Button size="large" data-action="empty-new-conversation" onPress={() => { props.onNew(); }}>{et("conversations.new")}</Button>}
              name="conversations"
            >
              {props.frame === null ? et("conversations.lineOutside") : et("conversations.line")}
            </EmptyState>
          </div>
        </Match>
        <Match when={shownCount() === 0}>
          <EmptyState
            figure="fish"
            area="pane"
            title={clt("none.title")}
            actions={<Button size="large" data-action="clear-conversation-filters" onPress={() => { search.clear(); }}>{clt("none.showAll")}</Button>}
            name="conversations-filtered"
          >
            {searchedCount() > 0 ? clt("none.filter") : clt("none.query", { query: filter().appliedQuery().trim() })}
          </EmptyState>
        </Match>
        <Match when={true}>
          {menu.error}
          <KeptScopeContext.Provider value={listScope}>
          <SelectList
            class={LL.CLIST}
            id="cv-rows"
            label={props.label}
            // Its scroll, kept per place: a workspace's in that workspace (pruned with it), Home's on this machine.
            keep={`dock.list:${props.frame ?? "home"}`}
            // A workspace's panel holds that workspace's rows alone: flat, with no group heading
            // (Home groups them by workspace). Its one group stays groups()[0] for reordering.
            items={props.frame === null ? undefined : groups().flatMap((g) => g.rows)}
            groups={props.frame === null ? groups() : undefined}
            groupItems={(group) => group.rows}
            groupLabel={(group) => (
              <>
                <WorkspaceMark slug={group.slug} /> {group.slug === null ? OUTSIDE_LABEL : <span title={group.name}>{cutName(group.name)}</span>}{" "}
                <span class={LL.CLIST_COUNT}>· {group.rows.length}</span>
              </>
            )}
            itemKey={(c) => c.id}
            selected={selected()}
            onSelectionChange={setSelected}
            current={(c) => conversationParam() === c.id}
            activateOn="click"
            onActivate={(c) => { navigate(conversationHref(props.frame, c.id, c.workspace)); }}
            onMenu={(c, at, row) => { menu.show(c.id, at, row); }}
            arrange={arrange}
            movable={(c) => (places().get(c.id)?.depth ?? 0) === 0}
            onExpand={onExpand}
            // Its rows hold buttons (the fold toggle, the tags): a treegrid's rows, not a listbox's options.
            treegrid={{ level: (c) => (places().get(c.id)?.depth ?? 0) + 1, expanded: (c) => ((places().get(c.id)?.children ?? 0) > 0 ? !foldedConversations().has(c.id) : undefined) }}
            sortOptions={CONVERSATION_SORTS}
            sort={conversationSort()}
            onSortChange={sortMenu.onChange}
            sortMenu="none"
            onReorder={filtering() ? undefined : reorder}
            manualOrder
          >
            {(c, row) => (
              <ConversationRow
                conversation={c}
                place={places().get(c.id)}
                parent={parents().get(c.preparedBy?.conversation ?? "")}
                needsYouBelow={needsBelow().get(c.id)}
                focused={row.focused()}
                onPickTag={(tag) => { filter().addTag(tag); }}
              />
            )}
          </SelectList>
          </KeptScopeContext.Provider>
          {menu.view}
        </Match>
      </Switch>
      <Show when={!props.full}>
        <div class={LL.CLIST_FOOT}>
          <span class="text-xs text-muted" data-list-count="">
            {listFootText(all().length - done() - ended(), done(), ended())}
          </span>
          <span class="flex-1" />
          <ButtonLink
            emphasis="low"
            tone="primary"
            href={conversationsHref()}
            title={clt(props.frame === null ? "foot.fullViewHint" : "foot.allHint")}
            data-action="full-view"
            onPress={(e) => { followLink(e, conversationsHref()); }}
          >
            <Icon name="maximize-2" />
            {clt(props.frame === null ? "foot.fullView" : "foot.all")}
          </ButtonLink>
        </div>
      </Show>
    </section>
  );
}
