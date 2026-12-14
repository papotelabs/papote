// Settings' search, above the side list (SettingsNav.tsx holds the text): the box, and what a text
// finds, drawn in place of the categories: each category with a page found, those pages under it,
// and under a page's name the card it was found by when its own name did not match. A page found
// by a card opens on that card (`#<anchor>`, ringed by SettingsView). What is found is
// state/settingsSearch.ts's. Keys: Escape empties the box, Enter opens the first page found, ↓
// goes from the box to the pages found, ↑ and ↓ move among them, ↑ on the first goes back.

import { For, Show } from "solid-js";
import { ring } from "../../state/links";
import { navigate, pluginSettingsHref, settingsHref } from "../../state/router";
import { SETTINGS_ROOT, anchorSelector } from "../../state/settingsAnchor";
import { hitsByCategory, type SearchHit } from "../../state/settingsSearch";
import { Glyph, TextField } from "../lib";
import { SETTINGS_PAGES, settingsCategory } from "./categories";
import { SIDENAV_FOUND, SIDENAV_FOUND_CARD, SIDENAV_FOUND_GROUP, SIDENAV_FOUND_LINK, SIDENAV_FOUND_NAME, SIDENAV_FOUND_TEXT, SIDENAV_SEARCH } from "./look";
import { sv } from "./settingsViewStrings";

/** The selector of a page found, for the keys and the tests. */
export const HIT = "a[data-search-hit]";

/** Where a page found leads in the workspace `slug`: the page, on the card it was found by when that has an anchor. */
export function hitHref(hit: SearchHit, slug: string): string {
  const { page, plugin } = hit.entry;
  if (page === null) return pluginSettingsHref(plugin ?? "", slug);
  const anchor = hit.card?.anchor ?? null;
  return `${settingsHref(page, slug)}${anchor === null ? "" : `#${encodeURIComponent(anchor)}`}`;
}

/**
 * Opens a page found, from Enter in the box or a click on its entry: the address moves to it, and
 * when it already stood there (the same page, the same card) the card it was found by is brought
 * into view and ringed all the same, which SettingsView, following the address, would not do.
 */
export function openHit(hit: SearchHit, slug: string): void {
  const at = () => `${window.location.pathname}${window.location.search}${window.location.hash}`;
  const before = at();
  navigate(hitHref(hit, slug));
  if (at() !== before) return;
  const selector = anchorSelector(hit.card?.anchor ?? "");
  if (selector !== null) ring(selector, SETTINGS_ROOT);
}

/** A click the shell follows in place: the main button, no modifier (followLink's test). */
function plainClick(e: MouseEvent): boolean {
  return !e.defaultPrevented && e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;
}

export function SearchBox(props: {
  query: string;
  onQuery: (text: string) => void;
  /** Enter: open the first page found. */
  onOpen: () => void;
  /** ↓: go to the pages found. */
  onDown: () => void;
  ref: (el: HTMLInputElement) => void;
}) {
  return (
    <TextField
      ref={props.ref}
      type="search"
      search
      class={SIDENAV_SEARCH}
      label={sv("search.label")}
      labelHidden
      placeholder={sv("search.placeholder")}
      maxLength={100}
      autocomplete="off"
      spellcheck={false}
      value={props.query}
      data-part="settings-search"
      onInput={(v) => { props.onQuery(v); }}
      onSubmit={() => { props.onOpen(); }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && props.query !== "") {
          // Empties the box only: the panel or dialog around keeps its own Escape for the next press.
          e.preventDefault();
          e.stopPropagation();
          props.onQuery("");
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          props.onDown();
        }
      }}
    />
  );
}

export function Found(props: {
  hits: readonly SearchHit[];
  slug: string;
  /** The page or the plugin's page shown now: its entry is marked. */
  page: string | null;
  plugin: string | null;
  /** A page found was opened in place. */
  onOpened: () => void;
  /** ↑ on the first page found: back to the box. */
  onBack: () => void;
  /** Escape: the box emptied, the focus back in it. */
  onClear: () => void;
}) {
  const move = (e: KeyboardEvent & { currentTarget: HTMLElement }) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      props.onClear();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const links = [...e.currentTarget.querySelectorAll<HTMLElement>(HIT)];
    const at = links.findIndex((a) => a === document.activeElement);
    if (at < 0) return;
    e.preventDefault();
    if (e.key === "ArrowUp" && at === 0) props.onBack();
    else links[e.key === "ArrowDown" ? at + 1 : at - 1]?.focus();
  };
  return (
    // The keys of the links inside, not a control of its own.
    <div class={SIDENAV_FOUND} role="group" aria-label={sv("search.results")} data-part="settings-found" onKeyDown={move}>
      <For each={hitsByCategory(props.hits)}>
        {(group) => (
          <div class={SIDENAV_FOUND_GROUP} role="group" aria-label={group.label} data-found-category={group.category}>
            <span class={SIDENAV_FOUND_NAME} aria-hidden="true">
              <Glyph name={settingsCategory(group.category).icon} /> {group.label}
            </span>
            <For each={group.hits}>
              {(hit) => {
                const href = () => hitHref(hit, props.slug);
                const here = () => (hit.entry.page === null ? props.plugin === hit.entry.plugin : props.plugin === null && props.page === hit.entry.page);
                const icon = () => SETTINGS_PAGES.find((p) => p.id === hit.entry.page)?.icon ?? "plug";
                return (
                  <a
                    class={SIDENAV_FOUND_LINK}
                    href={href()}
                    aria-current={here() ? "page" : undefined}
                    data-search-hit=""
                    data-settings-link={hit.entry.page ?? undefined}
                    data-plugin-settings-link={hit.entry.plugin ?? undefined}
                    onClick={(e) => {
                      // A modified click opens it elsewhere: the search stays.
                      if (!plainClick(e)) return;
                      e.preventDefault();
                      openHit(hit, props.slug);
                      props.onOpened();
                    }}
                  >
                    <Glyph name={icon()} />
                    <span class={SIDENAV_FOUND_TEXT}>
                      <span>{hit.entry.label}</span>
                      <Show when={hit.card?.title}>
                        {(title) => <span class={SIDENAV_FOUND_CARD} data-part="found-card">{title()}</span>}
                      </Show>
                    </span>
                  </a>
                );
              }}
            </For>
          </div>
        )}
      </For>
    </div>
  );
}
