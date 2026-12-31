// The conversations panel: the list, the start form, or one conversation (from `?c`). The same
// panel in a workspace (its conversations) and on Home (every conversation, grouped by
// workspace, those outside any first: wiki App shell and workspace, The panel).

import { cx } from "../lib/native";
import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { OUTSIDE_LABEL, type ConversationGroup } from "../../state/conversationGroups";
import { filterByStates, filterByTags, listFilterOf, searchGroups, stateCounts, tagOptions } from "../../state/conversationFilter";
import { createStableGroups } from "../../state/stableGroups";
import { clt, foldText, listFootText, resultText } from "../../state/conversationListStrings";
import { CONVERSATION_SORTS, chooseConversationSort, conversationOrders, conversationSort, moveConversations, shownGroups } from "../../state/conversationOrder";
import { agentsOf, choices, loadWorkspaceAgents } from "../../state/choices";
import { PLACE_LABEL, STATE_LABEL, formatCost, formatWhen, waitsForPlace } from "../../state/format";
import { compacting } from "../../state/conversationCompact";
import { MAX_INDENT, ancestorsOf, foldedConversations, nestConversations, pruneConversationFolds, setConversationFold, toggleConversationFold, treePlaces, unfoldConversations, type TreePlace } from "../../state/conversationTree";
import type { ReorderTarget } from "../lib/listOrder";
import { cvt, titleOrUntitled } from "../../state/conversationStrings";
import { agentLabel } from "../../state/pame";
import { rowMeta } from "../../state/conversationRowMeta";
import { levelNameIn, loadLevelNames } from "../../state/levels";
import { setPhoneConvo, setStartingNew, startingNew } from "../../state/layout";
import { conversationHref, conversationParam, conversationsHref, followLink, navigate } from "../../state/router";
import { AgentAvatar, WorkspaceAvatar } from "../brand/Avatar";
import { avatarOfWorkspace } from "../../state/workspaceAvatars";
import { EmptyState } from "../brand/EmptyState";
import { et } from "../../state/emptyStrings";
import { cutName } from "../../state/textCut";
import { ConversationView } from "./ConversationView";
import { CostEstimate } from "./ProviderNotes";
import { createRowMenu } from "./RowMenu";
import { StartForm } from "./StartForm";
import { ListTools, SearchToggle } from "./ListTools";
import { MetaPills } from "./MetaPills";
import { createListSearch } from "./listSearch";
import { TagList } from "./TagList";
import { taskUnsent } from "./suggestion";
import { Button, ButtonLink, Chip, SelectList } from "../lib";
import { Icon } from "../lib/Icon";
import { MIRROR_RTL } from "../lib/look";
import * as L from "./look";
import { contextMenu } from "../lib/contextMenu";
import { anchorToasts } from "../frame/toastAnchor";
import { emptyListEntries } from "./dockMenus";
import { LOADING_LINE, WS_ICO_NONE_SM } from "../look";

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
  const starting = startingNew;
  const setStarting = setStartingNew;
  onCleanup(() => setStarting(false));
  const open = conversationParam;
  const frame = () => props.workspace?.slug ?? null;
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
          onCancel={() => setStarting(false)}
          onStarted={() => setStarting(false)}
        />
      </Match>
      <Match when={true}>
        <ConversationList
          list={props.list}
          frame={frame()}
          label={props.workspace ? `Conversations of ${props.workspace.name}` : "Conversations, by workspace"}
          workspaceName={props.workspace?.name ?? null}
          onNew={() => setStarting(true)}
        />
      </Match>
    </Switch>
  );
}

/** The mark of a prepared or proposed conversation whose task waits to be sent. */
const UNSENT_MARK = "✎";

/**
 * A conversation's state: its mark and its words (`st-l`; a narrow place may keep the mark alone,
 * the words then read to a screen reader and shown in the tooltip; Ended keeps its words always).
 * `compacting`: a compaction of it runs (state/conversationCompact.ts), so the chip says
 * "Compacting…" in Working's look, its mark turning. `waiting`: a working conversation waits for a
 * free process place (state/format.ts's `waitsForPlace`), so it says "Waiting for a place" in
 * Working's look, its mark standing still. `unsent`: its task waits to be sent (suggestion.ts's
 * `taskUnsent`), so it says "Not sent" in Your turn's look. `data-state` keeps the conversation's
 * state either way.
 */
export function StateChip(props: { state: Conversation["state"]; compacting?: boolean; unsent?: boolean; waiting?: boolean }) {
  const look = (): Conversation["state"] => (props.compacting ? "working" : props.state);
  const waits = () => props.waiting === true && props.state === "working" && !props.compacting;
  const unsent = () => props.unsent === true && props.compacting !== true && !waits();
  const text = () => {
    if (props.compacting) return cvt("compact.chip");
    if (waits()) return PLACE_LABEL.text;
    return unsent() ? cvt("state.unsent") : STATE_LABEL[props.state].text;
  };
  const mark = () => {
    if (waits()) return PLACE_LABEL.mark;
    return unsent() ? UNSENT_MARK : STATE_LABEL[look()].mark;
  };
  return (
    <span
      class={L.ST[look()]}
      data-state={props.state}
      data-compacting={props.compacting ? "" : undefined}
      data-waiting={waits() ? "place" : undefined}
      data-unsent={unsent() ? "" : undefined}
      title={unsent() ? cvt("state.unsentHint") : text()}
    >
      <span class={waits() ? "" : L.ST_MARK[look()]} aria-hidden="true">{mark()}</span>
      <span class={look() === "ended" ? undefined : "st-l"}> {text()}</span>
    </span>
  );
}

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
  const filtering = () => filter().filtered();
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
  const parents = createMemo(() => new Map(all().map((c) => [c.id, c])));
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
      <div class={L.DOCK_HEAD} ref={anchorToasts}>
        <Show when={props.full} fallback={<h2>Conversations</h2>}><h1 class={L.DOCK_H1}>Conversations</h1></Show>
        <span class="flex-1" />
        <Show when={all().length > 0}><SearchToggle search={search} /></Show>
        <Button tone="primary" data-action="new-conversation" onPress={() => { props.onNew(); }}>
          ＋ New
        </Button>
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
          <SelectList
            class={L.CLIST}
            id="cv-rows"
            label={props.label}
            // A workspace's panel holds that workspace's rows alone: flat, with no group heading
            // (Home groups them by workspace). Its one group stays groups()[0] for reordering.
            items={props.frame === null ? undefined : groups().flatMap((g) => g.rows)}
            groups={props.frame === null ? groups() : undefined}
            groupItems={(group) => group.rows}
            groupLabel={(group) => (
              <>
                <WorkspaceMark slug={group.slug} /> {group.slug === null ? OUTSIDE_LABEL : <span title={group.name}>{cutName(group.name)}</span>}{" "}
                <span class={L.CLIST_COUNT}>· {group.rows.length}</span>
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
            onSortChange={(next) => { chooseConversationSort(next, props.list.groups); }}
            onReorder={filtering() ? undefined : reorder}
            manualOrder
          >
            {(c, row) => (
              <RowContent
                conversation={c}
                place={places().get(c.id)}
                parent={parents().get(c.preparedBy?.conversation ?? "")}
                focused={row.focused()}
                onPickTag={(tag) => { filter().addTag(tag); }}
              />
            )}
          </SelectList>
          {menu.view}
        </Match>
      </Switch>
      <Show when={!props.full}>
        <div class={L.CLIST_FOOT}>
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

/**
 * A row's content, inside the list's row (SelectList): its face, title, time, meta, state and cost.
 * A nested row is indented one step a level and draws the guide line of each level above it; a
 * parent's fold toggle follows its title (mockup: conversations, indent fix). `focused`: the row is
 * the list's tab stop, so its toggle is one too (Tab from the row), and no other row's is.
 */
function RowContent(props: { conversation: Conversation; place?: TreePlace; parent?: Conversation; focused?: boolean; onPickTag?: (tag: string) => void }) {
  const c = () => props.conversation;
  const depth = () => Math.min(props.place?.depth ?? 0, MAX_INDENT);
  const children = () => props.place?.children ?? 0;
  /** Every row below it, at any level: what its toggle hides, so what the toggle counts. */
  const below = () => props.place?.descendants ?? children();
  const folded = () => foldedConversations().has(c().id);
  /** Each guide line's place from the row's start, nearest level first. */
  const guides = () => Array.from({ length: depth() }, (_, level) => L.CROW_GUIDE_REM - (level + 1) * L.CROW_STEP_REM);
  /** Who started or prepared it, when the parent is listed: the tooltip says it, and screen readers read it. */
  const origin = () => {
    const by = c().preparedBy;
    if (by === undefined || props.parent === undefined) return undefined;
    const who = agentLabel(by.agent, agentsOf(c().workspace));
    return `${by.started === true ? "Started" : "Prepared"} by ${who}`;
  };
  const nested = () => (props.place?.parent === undefined || props.parent === undefined ? undefined : `nested under ${titleOrUntitled(props.parent.title)}`);
  const meta = () => {
    const workspace = c().workspace;
    return rowMeta(c(), choices.options, (id) => levelNameIn(workspace, id), agentsOf(workspace));
  };
  /** A click on the toggle is the toggle's alone: it neither selects nor opens the row. */
  const keep = (e: Event) => { e.stopPropagation(); };
  return (
    <span
      class={L.CROW}
      data-conversation={c().id}
      data-state={c().state}
      data-depth={depth() > 0 ? depth() : undefined}
      title={origin()}
      style={depth() > 0 ? { "margin-inline-start": `${String(depth() * L.CROW_STEP_REM)}rem` } : undefined}
    >
      <For each={guides()}>
        {(at) => <span class={L.CROW_GUIDE} data-part="tree-guide" aria-hidden="true" style={{ "inset-inline-start": `${String(at)}rem` }} />}
      </For>
      <Show when={origin()}>
        {(text) => <span class="sr-only" data-part="conversation-origin">{text()}{nested() === undefined ? "" : `, ${nested() ?? ""}`}. </span>}
      </Show>
      <AgentAvatar name={c().agent} workspace={c().workspace} size={24} class="mbs-[2px]" />
      <span class={L.CROW_MAIN}>
        <span class={L.CROW_TOP}>
          <span class={c().state === "ended" ? L.CROW_TITLE_ENDED : L.CROW_TITLE}>{titleOrUntitled(c().title)}</span>
          <Show when={children() > 0}>
            <span class={L.CROW_FOLD} onClick={keep} onDblClick={keep}>
              <Chip
                tone="primary"
                aria-label={foldText(below(), folded())}
                title={foldText(below(), folded())}
                aria-expanded={!folded()}
                tabIndex={props.focused === true ? 0 : -1}
                data-action="toggle-children"
                onPress={() => { toggleConversationFold(c().id); }}
              >
                <span class={folded() ? MIRROR_RTL : undefined} aria-hidden="true">{folded() ? "▸" : "▾"}</span>
                <span data-part="children-count">{below()}</span>
              </Chip>
            </span>
          </Show>
          <span class={L.CROW_WHEN}>{formatWhen(c().updatedAt)}</span>
        </span>
        <span class={L.CROW_META} title={meta()} data-part="row-meta">{meta()}</span>
        <TagList conversation={c()} class={L.CROW_TAGS} onPick={props.onPickTag} />
        <MetaPills conversation={c()} class={L.CROW_TAGS} />
      </span>
      <span class={L.CROW_SIDE}>
        <StateChip state={c().state} compacting={compacting(c().id)} unsent={taskUnsent(c())} waiting={waitsForPlace(c())} />
        <span class={L.COST}>{formatCost(c().costMicros)}<CostEstimate conversation={c()} /></span>
      </span>
    </span>
  );
}
