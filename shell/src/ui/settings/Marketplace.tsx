// Settings › Marketplace (`/settings/marketplace?ws=<ws>`): the plugins this Papote can use, as
// cards, with a search, the category chips, a source and a sort; then, in Advanced, where they
// come from and how they are updated (wiki: Updates and distribution; mockup settings-marketplace).
//
// The cards are the plugins this Papote has found, read from the `workspace/<slug>/plugins`
// snapshot of the workspace the page was opened in (it lists every plugin found, each with whether
// it is added there), and the plugins the saved sources list (`plugin.remoteList`, remotePlugins.ts),
// merged by id: one card per plugin (marketRemote.ts). A found card adds the plugin to that
// workspace or removes it, after a confirmation (PluginChangeDialog), and opens its store page
// (StorePage.tsx); a card only a source lists opens the install view of that source's package
// (SourceInstallPage). Install from folder or zip… (InstallPicker)
// opens the install view of a folder or a zip. Above the cards, a notice per source with a problem
// (SourceNotices); under the count line, the Updates strip (UpdatesStrip). The search, chips, source filter and sort run here, on the cards.
//
// `?show=added` narrows it to the plugins added to that workspace: the workspace's Plugins page,
// which `/w/<ws>/plugins[/catalogue]` leads to (MarketplaceHead links the two views).
//
// The search text is the address's `?q=` (wiki: URL format): read from it on load, Back and a
// keyword link; written back as one types, debounced, replacing the history entry, and at once on
// commit (Enter, leaving the field) so a card's link and Back carry what was typed.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import {
  installedFromSource,
  categoriesOf,
  filterItems,
  indexItems,
  marketItems,
  pluginCount,
  queryWords,
  withRemote,
  withoutExperimental,
  type SortOrder,
} from "../../state/marketplace";
import { groupCounts, groupName, searchedSources, sourceChoices, validSource } from "../../state/marketRemote";
import { experimentalPluginsOn, remoteOn } from "../../state/experimental";
import { xp } from "../../state/experimentalStrings";
import { mx, mxCount } from "../../state/marketStrings";
import { sourcesState, watchSources } from "../../state/pluginSources";
import { remoteState, watchRemote } from "../../state/remotePlugins";
import { listText } from "../../state/sourceRows";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import { queryParamOf } from "../../state/query";
import { pluginsMatch } from "../../state/pluginCountStrings";
import { followLink, marketplaceHref, navigate, searchParam, showAddedParam, withSearch } from "../../state/router";
import { EmptyFigure } from "../brand/EmptyFigure";
import { SearchIcon } from "../icons";
import { MarketplaceAdvanced } from "./MarketplaceAdvanced";
import { MarketplaceCard } from "./MarketplaceCard";
import { MarketplaceRemoteCard } from "./MarketplaceRemoteCard";
import { ExperimentalNote } from "./ExperimentalNote";
import { SourceNotices } from "./SourceNotices";
import { UpdatesStrip } from "./UpdatesStrip";
import { MarketplaceHead } from "./MarketplaceHead";
import { InstallPicker } from "./InstallPicker";
import { Button, ButtonLink, Chip, Select, TextField, type Choice } from "../lib";
import { SETTINGS_MAIN } from "./look";
import { CHIPS, MK_BROWSE_TOOLS, MK_COUNT, MK_EMPTY, MK_EMPTY_ACTS, MK_FILTERS, MK_RESULTS, MK_TOOLS, PLUG_GRID, SEARCH, SEARCH_COUNT } from "./marketLook";
import { LOADING_LINE, NOTICE_BAD } from "../look";

/** How long typing pauses before the address follows the field. */
const TYPING_DEBOUNCE_MS = 300;

const SORT_CHOICES: Choice[] = [
  { value: "relevance", label: mx("sort.relevance") },
  { value: "recent", label: mx("sort.recent") },
  { value: "name", label: mx("sort.name") },
];
const sortOf = (v: string): SortOrder => (v === "name" || v === "recent" ? v : "relevance");

export function Marketplace(props: { snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const plugins = usePlugins(slug);
  /** The workspace's Plugins page: only the plugins added to it. */
  const addedOnly = () => showAddedParam();
  onCleanup(watchRemote());
  onCleanup(watchSources());
  /** Every plugin found, the source row's Reload reads them all; `allItems` adds those only a source lists. */
  const foundItems = createMemo(() => marketItems(plugins().data));
  // Experimental plugins only while their flag is on (an added one stays, so it can be removed).
  const allItems = createMemo(() => withoutExperimental(withRemote(foundItems(), remoteState.plugins), experimentalPluginsOn()));
  const items = createMemo(() => (addedOnly() ? allItems().filter((i) => i.added) : allItems()));
  // A memo, so Reload reads the keys as they stand without running the page's reads again.
  const foundKeys = createMemo(() => (plugins().status === "ready" ? foundItems().map((i) => i.id) : null));
  const indexed = createMemo(() => indexItems(items()));
  const categories = createMemo(() => categoriesOf(items()));
  const nameOf = (id: string) => nameIn(plugins().data, id);
  /** A card’s name, found or only listed by a source: the Updates strip names plugins by it. */
  const cardName = (id: string) => allItems().find((i) => i.id === id)?.name ?? nameOf(id);

  const [query, setQuery] = createSignal(searchParam() ?? "");
  const [category, setCategory] = createSignal<string | null>(null);
  const [picked, setSource] = createSignal<string>("all");
  const sourceOptions = createMemo(() => sourceChoices(sourcesState.sources));
  /** The source picked, or All when it can no longer be (removed, turned off, a problem since). */
  const source = () => validSource(picked(), sourceOptions());
  const [sort, setSort] = createSignal<SortOrder>("relevance");
  const [advOpen, setAdvOpen] = createSignal(false);

  // Field → address: debounced while typing, replacing the entry; at once on commit or clear.
  let pending: ReturnType<typeof setTimeout> | undefined;
  const cancelWrite = () => {
    if (pending !== undefined) clearTimeout(pending);
    pending = undefined;
  };
  const writeNow = () => {
    cancelWrite();
    navigate(withSearch(query()), { replace: true });
  };
  const flushWrite = () => {
    if (pending !== undefined) writeNow();
  };
  const onType = (text: string) => {
    setQuery(text);
    cancelWrite();
    pending = setTimeout(writeNow, TYPING_DEBOUNCE_MS);
  };
  onCleanup(cancelWrite);
  // Address → field: Back and Forward, a keyword link from a store page. Our own writes match
  // the field already, so typing is never undone.
  createEffect(
    on(
      searchParam,
      (q) => {
        if (q === queryParamOf(query())) return;
        cancelWrite();
        setQuery(q ?? "");
      },
      { defer: true },
    ),
  );
  /** The `q` a card's link carries, so the store page's back link restores this search. */
  const cardQuery = createMemo(() => queryParamOf(query()));

  const shown = createMemo(() =>
    filterItems(indexed(), { query: query(), category: category(), source: source(), sort: sort() }),
  );
  const searching = () => queryWords(query()).length > 0;
  /** The groups the cards come from, by priority: the count line's breakdown and its number of sources. */
  const groupsAll = createMemo(() => groupCounts(items(), sourcesState.sources));
  const groupsShown = createMemo(() => groupCounts(shown(), sourcesState.sources));
  const breakdown = () =>
    groupsShown().map((g) => mx("group.count", { name: groupName(g.group, sourcesState.sources), count: g.count })).join(" · ");
  const searched = createMemo(() => searchedSources(sourcesState.sources));
  /** "Searched local folders, Acme internal and Papote catalogue." */
  const searchedLine = () => mx("empty.searched", { sources: listText([mx("group.local"), ...searched().searched]) });
  const skippedLine = () => {
    const skipped = searched().skipped;
    if (skipped.length === 0) return mx("empty.change");
    return mx("empty.skipped", { reasons: listText(skipped.map((s) => mx(`empty.why.${s.why}`, { name: s.name }))) });
  };
  const narrowed = () => searching() || category() !== null || source() !== "all";

  let sourcesHeading: HTMLHeadingElement | undefined;
  let searchInput: HTMLInputElement | undefined;
  const openSources = () => {
    setAdvOpen(true);
    // After the details element has opened.
    queueMicrotask(() => {
      // Its section from the top, so the notice above the heading shows too.
      sourcesHeading?.closest("section")?.scrollIntoView({ block: "start" });
      sourcesHeading?.focus({ preventScroll: true });
    });
  };
  const clearSearch = () => {
    setQuery("");
    writeNow();
    setCategory(null);
    setSource("all");
    searchInput?.focus();
  };

  const browseHref = () => marketplaceHref(slug(), cardQuery());
  /** "12 plugins from 3 sources"; with Remote marketplace off, "12 plugins installed or on this computer". */
  const countLine = () => {
    const plugins = pluginCount(shown().length);
    if (addedOnly()) return <>{plugins} added to {props.snapshot.workspace.name}</>;
    return remoteOn() ? mxCount("count.line", groupsShown().length, { plugins }) : mx("count.local", { plugins });
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="marketplace" data-show={addedOnly() ? "added" : "all"}>
      <MarketplaceHead workspace={props.snapshot.workspace} added={addedOnly()} query={cardQuery()} />


      <section class={MK_BROWSE_TOOLS} aria-label="Search and filters">
        <div class={MK_TOOLS}>
          <div class={SEARCH}>
            <SearchIcon />
            <TextField
              ref={searchInput}
              type="search"
              id="mk-search"
              data-refocus
              aria-label={addedOnly() ? "Search this workspace's plugins" : "Search the marketplace"}
              placeholder="Search name, description, category, publisher or keyword…"
              maxLength={200}
              autocomplete="off"
              spellcheck={false}
              value={query()}
              onInput={onType}
              onChange={flushWrite}
            />
            <span class={SEARCH_COUNT}>{mxCount("sources", groupsAll().length)}</span>
          </div>
          <Select
            aria-label={mx("filter.label")}
            data-filter="source"
            value={source()}
            options={sourceOptions()}
            onChange={(v) => setSource(v)}
          />
          <Select
            aria-label={mx("sort.label")}
            data-filter="sort"
            value={sort()}
            options={SORT_CHOICES}
            onChange={(v) => setSort(sortOf(v))}
          />
          <InstallPicker workspace={slug()} />
        </div>
        {/* The chips are the categories the plugins have (their manifests' `category`); none, no row. */}
        <Show when={categories().length > 0}>
          <div class={MK_FILTERS}>
            <fieldset class={`m-0 min-inline-0 border-0 p-0 ${CHIPS}`} aria-label="Category">
              <Chip selected={category() === null} onPress={() => setCategory(null)}>
                All
              </Chip>
              <For each={categories()}>
                {(c) => (
                  <Chip selected={category() === c} data-category={c} onPress={() => setCategory(c)}>
                    {c}
                  </Chip>
                )}
              </For>
            </fieldset>
          </div>
        </Show>
      </section>

      <Show when={!addedOnly()}>
        {/* Remote marketplace off (Settings › Experimental): one quiet line where the source notices were. */}
        <Show when={remoteOn()} fallback={<ExperimentalNote text={xp("off.remote")} workspace={slug()} flag="remoteMarketplace" />}>
          <SourceNotices onOpenSources={openSources} />
        </Show>
      </Show>

      <Switch>
        <Match when={plugins().status === "error"}>
          <div class={NOTICE_BAD} role="alert" data-view-error="marketplace">
            The plugins could not be listed: {plugins().error}
          </div>
        </Match>
        <Match when={plugins().status === "loading"}>
          <output class={LOADING_LINE}>Loading the plugins…</output>
        </Match>
        <Match when={items().length === 0 && addedOnly()}>
          <section class={MK_EMPTY} aria-labelledby="mk-none-h" data-empty="workspace-plugins">
            <EmptyFigure name="fish" area="page" size="stacked" ground="surface" />
            <h2 id="mk-none-h">No plugin is added to {props.snapshot.workspace.name} yet</h2>
            <p class="text-sm text-muted">Add one from the marketplace; it shows here once added.</p>
            <div class={MK_EMPTY_ACTS}>
              <ButtonLink tone="primary" size="large" href={browseHref()} data-action="browse-marketplace-empty" onPress={(e) => { followLink(e, browseHref()); }}>
                Browse the marketplace
              </ButtonLink>
            </div>
          </section>
        </Match>
        <Match when={items().length === 0}>
          <section class={MK_EMPTY} aria-labelledby="mk-none-h" data-empty="catalogue">
            <h2 id="mk-none-h">No plugin found</h2>
            <p class="text-sm text-muted">{mx("empty.none")}</p>
          </section>
        </Match>
        <Match when={shown().length === 0}>
          <section class={MK_EMPTY} aria-labelledby="mk-empty-h" data-empty="search" aria-live="polite">
            <EmptyFigure name="fish" area="page" size="stacked" ground="surface" />
            <h2 id="mk-empty-h">
              <Show when={searching()} fallback="No plugin matches these filters">
                No plugin matches “{query().trim()}”
              </Show>
            </h2>
            <p class="text-sm text-muted">
              {searchedLine()} {skippedLine()}{" "}
              <Button emphasis="low" aria-controls="advanced" data-action="open-sources" onPress={openSources}>
                Advanced › Sources
              </Button>
              .
            </p>
            <div class={MK_EMPTY_ACTS}>
              <Button size="large" emphasis="low" icon="x" onPress={clearSearch}>Clear search</Button>
            </div>
          </section>
        </Match>
        <Match when={true}>
          <section class={MK_RESULTS} aria-labelledby="mk-count-h">
            <div class={MK_COUNT} aria-live="polite">
              <b id="mk-count-h">
                <Show
                  when={searching()}
                  fallback={countLine()}
                >
                  {pluginsMatch(shown().length)} “{query().trim()}”
                </Show>
              </b>
              <span class="text-xs text-muted">
                <Show when={searching()} fallback={<>{breakdown()} · {mx(`sorted.${sort()}`)}</>}>
                  {mxCount("count.searchFrom", groupsShown().length)}
                </Show>
              </span>
              <Show when={narrowed()}>
                <span class="flex-1" />
                <Button emphasis="low" icon="x" onPress={clearSearch}>Clear search</Button>
              </Show>
            </div>
            <UpdatesStrip nameOf={cardName} />
            <div class={PLUG_GRID} id="mk-grid">
              <For each={shown()}>
                {(item) => (
                  <Show
                    when={item.kind === "remote" ? item.remote : null}
                    fallback={
                      <MarketplaceCard
                        item={item}
                        workspace={slug()}
                        workspaceName={props.snapshot.workspace.name}
                        query={cardQuery()}
                        nameOf={nameOf}
                      />
                    }
                  >
                    {(remote) => (
                      <MarketplaceRemoteCard
                        item={item}
                        remote={remote()}
                        workspace={slug()}
                        workspaceName={props.snapshot.workspace.name}
                        query={cardQuery()}
                      />
                    )}
                  </Show>
                )}
              </For>
            </div>
          </section>
        </Match>
      </Switch>

      <MarketplaceAdvanced
        open={advOpen()}
        onToggle={setAdvOpen}
        found={foundKeys()}
        nameOf={nameOf}
        installedFrom={(id) => installedFromSource(foundItems(), id)}
        sourcesRef={(el) => { sourcesHeading = el; }}
        workspace={slug()}
      />
    </div>
  );
}
