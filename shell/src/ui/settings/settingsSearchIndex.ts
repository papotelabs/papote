// What Settings' search reads (state/settingsSearch.ts), built once: per sub-page, the shell places
// of the core's `places.json` on it (the cards `find_place` knows, by title and description), then
// the page's own lead from the strings files. No list of card titles is kept here, so a renamed
// card is found by its new name as soon as its place says it (test/places.test.ts keeps the
// table true to the shell).

import placesText from "../../../../crates/papote-core/src/places.json?raw";
import { at } from "../../state/agentStrings";
import { SETTINGS_PAGE_IDS, type PageGates, type SettingsPageId } from "../../state/settingsCategories";
import { placeCards, searchEntries, type SearchCard, type SearchEntry } from "../../state/settingsSearch";
import { gs } from "./generalStrings";
import { categoryLabel, pageLabel, pageLead } from "./settingsViewStrings";

/** The leads written in another file than the frame's. No workspace is named: its name is not a setting. */
const OTHER_LEADS: Partial<Record<SettingsPageId, () => string>> = {
  "papote/general": () => gs("page.intro"),
  "papote/appearance": () => gs("look.intro"),
  "agents/agent-defaults": () => `${at("general.title")}. ${at("intro", { workspace: "" })}`,
};

function parsed(): unknown {
  try {
    return JSON.parse(placesText);
  } catch {
    // The table is the core's own file: unreadable, the labels and leads are still searched.
    return [];
  }
}

let index: Map<SettingsPageId, SearchCard[]> | undefined;

/** Each sub-page's cards: its places, then its lead. Read on the first search. */
function cards(): Map<SettingsPageId, SearchCard[]> {
  if (index !== undefined) return index;
  const built = placeCards(parsed());
  for (const page of SETTINGS_PAGE_IDS) {
    const lead = pageLead(page, "") ?? OTHER_LEADS[page]?.() ?? null;
    if (lead !== null) built.set(page, [...(built.get(page) ?? []), { title: "", description: lead, anchor: null }]);
  }
  index = built;
  return built;
}

/** The entries the search reads now: the pages the side list shows, and the plugins added to the workspace. */
export function settingsSearchEntries(gates: PageGates, plugins: readonly { id: string; name: string }[]): SearchEntry[] {
  return searchEntries(gates, { category: categoryLabel, page: pageLabel }, cards(), plugins);
}
