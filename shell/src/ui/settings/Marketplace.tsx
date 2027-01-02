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
// The search text is the address's `?q=` (wiki: URL format), kept in step by
// state/searchParamSync.ts. The empty states are MarketplaceEmpty's, the cards MarketplaceResults'.
// The category chip, the source, the sort and the Advanced fold are kept on this machine (state/kept.ts).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createMemo, onCleanup } from "solid-js";
import { keptRead, keptSignal } from "../../state/kept";
import { InvestigateError } from "../InvestigateButton";
import {
  installedFromSource,
  categoriesOf,
  filterItems,
  indexItems,
  marketItems,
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
import { listText } from "../../state/catalog";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import { pluginsCount, pluginsMatch } from "../../state/pluginCountStrings";
import { marketplaceHref, navigate, searchParam, showAddedParam, withSearch } from "../../state/router";
import { createSearchParamSync } from "../../state/searchParamSync";
import { SearchIcon } from "../icons";
import { MarketplaceAdvanced } from "./MarketplaceAdvanced";
import { AddedEmpty, CatalogueEmpty, SearchEmpty } from "./MarketplaceEmpty";
import { MarketplaceResults } from "./MarketplaceResults";
import { ExperimentalNote } from "./ExperimentalNote";
import { SourceNotices } from "./SourceNotices";
import { MarketplaceHead } from "./MarketplaceHead";
import { InstallPicker } from "./InstallPicker";
import { Chip, ClearSearchButton, Select, TextField, type Choice } from "../lib";
import { SETTINGS_MAIN } from "./look";
import { CHIPS, MK_BROWSE_TOOLS, MK_FILTERS, MK_INSTALL, MK_SELECTS, MK_TOOLS, SEARCH } from "./marketLook";
import { LOADING_LINE, NOTICE_BAD } from "../look";

/** How long typing pauses before the address follows the field. */
const TYPING_DEBOUNCE_MS = 300;

const SORT_CHOICES: Choice[] = [
  { value: "relevance", label: mx("sort.relevance") },
  { value: "recent", label: mx("sort.recent") },
  { value: "name", label: mx("sort.name") },
];
const sortOf = (v: string): SortOrder => (v === "name" || v === "recent" ? v : "relevance");

const keptCategoryChip = keptSignal("settings.marketplace.category", "", keptRead.text(200));
/** A source's id, or all; one gone since is All when read (`validSource`). */
const keptSource = keptSignal("settings.marketplace.source", "all", keptRead.text(300));
const keptSort = keptSignal("settings.marketplace.sort", "relevance", keptRead.oneOf(["relevance", "recent", "name"]));
const keptAdvanced = keptSignal("settings.marketplace.advanced", false, keptRead.boolean);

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

  const search = createSearchParamSync({
    param: searchParam,
    write: (text) => { navigate(withSearch(text), { replace: true }); },
    debounceMs: TYPING_DEBOUNCE_MS,
  });
  const query = search.query;
  // The chip, the source, the sort and the Advanced fold are kept on this machine, as the plugins are its own.
  const [keptCategory, setKeptCategory] = keptCategoryChip;
  /** The chip picked, or none when no card is in that category now. */
  const category = () => { const c = keptCategory(); return c !== "" && categories().some((k) => k === c) ? c : null; };
  const setCategory = (c: string | null) => { setKeptCategory(c ?? ""); };
  const [picked, setSource] = keptSource;
  const sourceOptions = createMemo(() => sourceChoices(sourcesState.sources));
  /** The source picked, or All when it can no longer be (removed, turned off, a problem since). */
  const source = () => validSource(picked(), sourceOptions());
  const [keptSortOrder, setSortKept] = keptSort;
  const sort = () => sortOf(keptSortOrder());
  const setSort = (s: SortOrder) => { setSortKept(s); };
  const [advOpen, setAdvOpen] = keptAdvanced;

  /** The `q` a card's link carries, so the store page's back link restores this search. */
  const cardQuery = search.carried;

  const shown = createMemo(() =>
    filterItems(indexed(), { query: query(), category: category(), source: source(), sort: sort() }),
  );
  const searching = () => queryWords(query()).length > 0;
  /** The groups the cards come from, by priority: the count line's breakdown and its number of sources. */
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
  const filtered = () => category() !== null || source() !== "all";
  const narrowed = () => searching() || filtered();
  /** Clear's words, by what narrows the list: the search, the filters (a category, a source), or both. */
  const clearLabel = () => (searching() ? mx(filtered() ? "search.clearAll" : "search.clear") : mx("search.clearFilters"));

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
    search.set("");
    setCategory(null);
    setSource("all");
    searchInput?.focus();
  };

  const browseHref = () => marketplaceHref(slug(), cardQuery());
  /** "12 plugins from 3 sources"; with Remote marketplace off, "12 plugins installed or on this computer"; a search's matches. */
  const countLine = () => {
    if (searching()) return mx("count.matches", { matches: pluginsMatch(shown().length), query: query().trim() });
    const plugins = pluginsCount(shown().length);
    if (addedOnly()) return mx("count.added", { plugins, workspace: props.snapshot.workspace.name });
    return remoteOn() ? mxCount("count.line", groupsShown().length, { plugins }) : mx("count.local", { plugins });
  };
  const countDetail = () =>
    searching() ? mxCount("count.searchFrom", groupsShown().length) : mx("count.breakdown", { groups: breakdown(), sorted: mx(`sorted.${sort()}`) });

  return (
    <div class={SETTINGS_MAIN} data-settings-page="marketplace" data-show={addedOnly() ? "added" : "all"}>
      <MarketplaceHead workspace={props.snapshot.workspace} added={addedOnly()} query={cardQuery()} />


      <section class={MK_BROWSE_TOOLS} aria-label={mx("search.region")}>
        <div class={MK_TOOLS}>
          <div class={SEARCH}>
            <SearchIcon />
            <TextField
              ref={searchInput}
              type="search"
              id="mk-search"
              data-refocus
              aria-label={addedOnly() ? mx("search.labelAdded") : mx("search.label")}
              placeholder={mx("search.placeholder")}
              maxLength={200}
              autocomplete="off"
              spellcheck={false}
              value={query()}
              onInput={search.type}
              onChange={search.commit}
            />
            <Show when={query() !== ""}>
              <ClearSearchButton onClear={() => { search.set(""); searchInput?.focus(); }} />
            </Show>
          </div>
          <div class={MK_SELECTS}>
            <Select
              aria-label={mx("filter.label")}
              data-filter="source"
              value={source()}
              options={sourceOptions()}
              onChange={(v) => { setSource(v); }}
            />
            <Select
              aria-label={mx("sort.label")}
              data-filter="sort"
              value={sort()}
              options={SORT_CHOICES}
              onChange={(v) => { setSort(sortOf(v)); }}
            />
          </div>
        </div>
        <div class={MK_FILTERS}>
          {/* The chips are the categories the plugins have (their manifests' `category`); none, no chips. */}
          <Show when={categories().length > 0}>
            <fieldset class={`m-0 min-inline-0 border-0 p-0 ${CHIPS}`} aria-label={mx("category.label")}>
              <Chip selected={category() === null} onPress={() => { setCategory(null); }}>
                {mx("category.all")}
              </Chip>
              <For each={categories()}>
                {(c) => (
                  <Chip selected={category() === c} data-category={c} onPress={() => { setCategory(c); }}>
                    {c}
                  </Chip>
                )}
              </For>
            </fieldset>
          </Show>
          <span class={MK_INSTALL}>
            <InstallPicker workspace={slug()} />
          </span>
        </div>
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
            {mx("list.error", { message: plugins().error ?? "" })}{" "}
            <InvestigateError surface="install" area="Marketplace" message={mx("list.error", { message: plugins().error ?? "" })} />
          </div>
        </Match>
        <Match when={plugins().status === "loading"}>
          <output class={LOADING_LINE}>{mx("list.loading")}</output>
        </Match>
        <Match when={items().length === 0 && addedOnly()}>
          <AddedEmpty workspaceName={props.snapshot.workspace.name} browseHref={browseHref()} />
        </Match>
        <Match when={items().length === 0}>
          <CatalogueEmpty />
        </Match>
        <Match when={shown().length === 0}>
          <SearchEmpty
            query={searching() ? query().trim() : ""}
            searched={searchedLine()}
            skipped={skippedLine()}
            onOpenSources={openSources}
            clearLabel={clearLabel()}
            onClear={clearSearch}
          />
        </Match>
        <Match when={true}>
          <MarketplaceResults
            items={shown()}
            count={countLine()}
            detail={countDetail()}
            narrowed={narrowed()}
            clearLabel={clearLabel()}
            onClear={clearSearch}
            workspace={slug()}
            workspaceName={props.snapshot.workspace.name}
            query={cardQuery()}
            nameOf={nameOf}
            cardName={cardName}
          />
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
