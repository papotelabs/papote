// Settings' side list (mockup settings/redo, "Settings frame"): the categories, and under the open
// one alone its sub-pages. A category's entry leads to its first sub-page. Plugins lists the
// Marketplace, then one page per plugin added to the workspace; Experimental lists MCP servers,
// and Security Connected accounts, only while its flag is on. A category with one page to show
// draws no sub-list: its entry is that page (Security with Connected accounts off). Experimental
// always draws its own, Features alone while MCP servers is off, so that turning the flag on from
// that page adds an entry and moves nothing. On a page under 44rem (look.ts, SIDE_LIST_BELOW_REM)
// the categories are a row of pills and the open one's pages a second row under them. Above them
// all, the search box (SettingsSearch.tsx: while a text is typed, the pages it finds stand in
// place of the categories) and "Ask the Settings agent" (AskSettingsAgent.tsx).

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Show, createEffect, createMemo, on } from "solid-js";
import { keptRead, keptSignal } from "../../state/kept";
import { pageGates } from "../../state/experimental";
import { pluginUpdates } from "../../state/pluginUpdates";
import { uxCount } from "../../state/pluginUpdateStrings";
import { pluginList, usePlugins } from "../../state/plugins";
import { followLink, pluginSettingsHref, settingsHref } from "../../state/router";
import { firstPage, visiblePages, type PageGates, type SettingsCategoryId, type SettingsPageId } from "../../state/settingsCategories";
import { searchSettings, searchWords } from "../../state/settingsSearch";
import { toastsBeside } from "../frame/toastAnchor";
import { Glyph } from "../lib";
import { AskSettingsAgent } from "./AskSettingsAgent";
import { SETTINGS_CATEGORIES, SETTINGS_PAGES, type SettingsCategory } from "./categories";
import { NAV_COUNT, NAV_DETAIL, SIDENAV, SIDENAV_CATS, SIDENAV_LINK, SIDENAV_NONE, SIDENAV_SUB, SIDENAV_SUBLINK, SIDENAV_TOP, SIDENAV_TREE } from "./look";
import { revealCurrent } from "./reveal";
import { Found, HIT, SearchBox, openHit } from "./SettingsSearch";
import { settingsSearchEntries } from "./settingsSearchIndex";
import { sv, svCount } from "./settingsViewStrings";

export interface NavPlace {
  /** The open category; null on an address the tree lacks. */
  category: SettingsCategoryId | null;
  /** The sub-page shown, or under which the page shown is (a store page under the Marketplace). */
  page: SettingsPageId | null;
  /** The plugin whose settings page is shown. */
  plugin: string | null;
  /** A page under `page` is shown: its entry is marked as the section, not as the page. */
  under: boolean;
}

/** How many entries a category's sub-list would hold: none is drawn for one. */
export function subCount(category: SettingsCategoryId, gates: PageGates, addedPlugins: number): number {
  return visiblePages(category, gates).length + (category === "plugins" ? addedPlugins : 0);
}

/** The side list's search as typed, kept on this machine until emptied or a page found is opened. */
const navSearch = keptSignal("settings.nav.search", "", keptRead.text(200), { draft: true });

export function SettingsNav(props: { place: NavPlace; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  // One entry per plugin added here (wiki: Plugin manifest, "The form").
  const plugins = usePlugins(slug);
  const added = () => pluginList(plugins().data).filter((p) => p.added !== null);
  // The search: while a text is typed, the pages it finds stand in place of the categories.
  const [query, setQuery] = navSearch;
  const hits = createMemo(() => (searchWords(query()).length === 0 ? null : searchSettings(query(), settingsSearchEntries(pageGates(), added()))));
  const status = () => {
    const found = hits();
    if (found === null) return "";
    return found.length === 0 ? sv("search.none") : svCount("search.count", found.length);
  };
  let nav: HTMLElement | undefined;
  let box: HTMLInputElement | undefined;
  const empty = () => {
    setQuery("");
    box?.focus();
  };
  /** Enter in the box: the first page found, the box emptied. */
  const openFirst = () => {
    const first = hits()?.[0];
    if (first === undefined) return;
    openHit(first, slug());
    setQuery("");
  };
  /** A page found was opened from its entry, which goes with the search: the focus moves to the page's entry in the list. */
  const opened = () => {
    setQuery("");
    queueMicrotask(() => { nav?.querySelector<HTMLElement>('a[aria-current="page"]')?.focus(); });
  };
  // The entry of the page shown, in view in its row and in the list, whose scroll is their own:
  // a plugin low in the list, or a sub-page off the end of its compact row, is seen marked. Again
  // when the added plugins arrive or change: a plugin's entry is drawn only then.
  const addedIds = () => added().map((p) => p.id).join("\n");
  createEffect(on(() => [props.place.category, props.place.page, props.place.plugin, hits() === null, addedIds()], () => {
    requestAnimationFrame(() => { if (nav) revealCurrent(nav); });
  }));
  return (
    <nav class={SIDENAV} aria-label={sv("title")} ref={(el) => { nav = el; toastsBeside(el); }}>
      <div class={SIDENAV_TOP}>
        <SearchBox
          ref={(el) => { box = el; }}
          query={query()}
          onQuery={setQuery}
          onOpen={openFirst}
          onDown={() => { nav?.querySelector<HTMLElement>(HIT)?.focus(); }}
        />
        <AskSettingsAgent workspace={slug()} />
      </div>
      {/* Says what the search found: read out as it changes, shown when it found nothing. */}
      <output class={hits()?.length === 0 ? SIDENAV_NONE : "sr-only"} data-part="settings-search-status">{status()}</output>
      <Show
        when={hits()}
        fallback={
          <div class={SIDENAV_TREE}>
            <div class={SIDENAV_CATS} data-part="settings-categories">
              <For each={SETTINGS_CATEGORIES}>
                {(c) => <Category category={c} place={props.place} workspace={props.snapshot.workspace.name} slug={slug()} added={added()} />}
              </For>
            </div>
          </div>
        }
      >
        {(found) => (
          <Show when={found().length > 0}>
            <Found hits={found()} slug={slug()} page={props.place.page} plugin={props.place.plugin} onOpened={opened} onBack={() => box?.focus()} onClear={empty} />
          </Show>
        )}
      </Show>
    </nav>
  );
}

function Category(props: { category: SettingsCategory; place: NavPlace; workspace: string; slug: string; added: readonly { id: string; name: string }[] }) {
  const id = () => props.category.id;
  const open = () => props.place.category === id();
  const href = () => settingsHref(firstPage(id()), props.slug);
  const pages = () => {
    const shown = visiblePages(id(), pageGates());
    return SETTINGS_PAGES.filter((p) => shown.includes(p.id));
  };
  // Experimental lists its pages even when Features is the only one: its list grows from that very
  // page (the MCP servers flag), and a row of pills appearing above it would move the switch pressed.
  const listed = () => open() && (id() === "experimental" || subCount(id(), pageGates(), props.added.length) > 1);
  /** With no sub-list the entry is the page itself. */
  const current = (): "page" | "true" | undefined => {
    if (!open()) return undefined;
    return listed() || props.place.under ? "true" : "page";
  };
  const offers = () => (id() === "plugins" ? pluginUpdates.offers.length : 0);
  return (
    <>
      <a
        class={SIDENAV_LINK}
        href={href()}
        aria-current={current()}
        data-category={id()}
        onClick={(e) => { followLink(e, href()); }}
      >
        <Glyph name={props.category.icon} /> {props.category.label}
        <Show when={id() === "workspace"}>
          <span class={NAV_DETAIL} data-part="nav-workspace">{props.workspace}</span>
        </Show>
        <Show when={offers() > 0}>
          <span class={NAV_COUNT} title={uxCount("nav.count", offers())} data-part="update-count">
            <span aria-hidden="true">{offers()}</span>
            <span class="sr-only">{uxCount("nav.count", offers())}</span>
          </span>
        </Show>
      </a>
      <Show when={listed()}>
        <div class={SIDENAV_SUB} role="group" aria-label={sv("nav.pages", { category: props.category.label })} data-category-pages={id()}>
          <For each={pages()}>
            {(p) => {
              const pageHref = () => settingsHref(p.id, props.slug);
              const here = () => props.place.plugin === null && props.place.page === p.id;
              return (
                <a
                  class={SIDENAV_SUBLINK}
                  href={pageHref()}
                  // A store page is under Marketplace: its entry stays marked, as the section.
                  aria-current={here() ? (props.place.under ? "true" : "page") : undefined}
                  data-settings-link={p.id}
                  onClick={(e) => { followLink(e, pageHref()); }}
                >
                  <Glyph name={p.icon} /> {p.label}
                </a>
              );
            }}
          </For>
          <Show when={id() === "plugins"}>
            <For each={props.added}>
              {(p) => (
                <a
                  class={SIDENAV_SUBLINK}
                  href={pluginSettingsHref(p.id, props.slug)}
                  aria-current={props.place.plugin === p.id ? "page" : undefined}
                  data-plugin-settings-link={p.id}
                  onClick={(e) => { followLink(e, pluginSettingsHref(p.id, props.slug)); }}
                >
                  <Glyph name="plug" /> {p.name}
                </a>
              )}
            </For>
          </Show>
        </div>
      </Show>
    </>
  );
}
