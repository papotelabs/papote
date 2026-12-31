// What Settings' search reads (state/settingsSearch.ts), built once: per sub-page, the shell places
// of the core's `places.json` on it (the cards `find_place` knows, by title and description), then
// the cards the page draws with their settings' labels, then the page's own lead. No word is
// copied here: the cards' titles and labels are the strings catalogues' the pages draw, so a
// renamed setting is found by its new name (test/places.test.ts keeps the places true to the shell).

import placesText from "../../../../crates/papote-core/src/places.json?raw";
import { at } from "../../state/agentStrings";
import { CLAUDE_FIELDS } from "../../state/claudeSettings";
import { COMMAND_FIELDS } from "../../state/commandSettings";
import { xp } from "../../state/experimentalStrings";
import { ns, POSITION_LABELS } from "../../state/notificationStrings";
import { pl } from "../../state/pluginLifeStrings";
import { pst } from "../../state/preparedSettingsStrings";
import { pt } from "../../state/providerStrings";
import { secx } from "../../state/secretStrings";
import { SETTINGS_PAGE_IDS, type PageGates, type SettingsPageId } from "../../state/settingsCategories";
import { placeCards, searchEntries, type SearchCard, type SearchEntry } from "../../state/settingsSearch";
import { alt } from "./automationLimitsStrings";
import { att } from "./autoTitleStrings";
import { cls } from "./claudeSettingsStrings";
import { cs } from "./commandSettingsStrings";
import { gs } from "./generalStrings";
import { lv } from "./levelStrings";
import { lt } from "./logSettingsStrings";
import { mss } from "./messageSettingsStrings";
import { nwt } from "./newWorkspacesStrings";
import { categoryLabel, pageLabel, pageLead } from "./settingsViewStrings";
import { tw } from "./thisWorkspaceStrings";

/** The leads written in another file than the frame's. No workspace is named: its name is not a setting. */
const OTHER_LEADS: Partial<Record<SettingsPageId, () => string>> = {
  "papote/general": () => gs("page.intro"),
  "papote/appearance": () => gs("look.intro"),
  "agents/agent-defaults": () => `${at("general.title")}. ${at("intro", { workspace: "" })}`,
};

/** A card as its page draws it: its title (shown under the page found), its id, its settings' labels. */
const card = (title: string, anchor: string | null, labels: readonly string[]): SearchCard => ({ title, description: labels.join(" · "), anchor });

/** The labels of the Commands fields of one group. */
const commandLabels = (group: "main" | "advanced") => COMMAND_FIELDS.filter((f) => f.group === group).map((f) => cs(`${f.key}.label`));

/**
 * Each page's cards and the labels of the settings in them, in the page's order. A setting inside
 * a collapsed Advanced is aimed at an element in it (its section's heading, `<id>-h`), which
 * `ring` opens Advanced to show; never at the closed section itself.
 */
const SETTING_CARDS: Partial<Record<SettingsPageId, () => SearchCard[]>> = {
  "papote/general": () => [
    card(lt("title"), "logs", [lt("lines.label"), lt("memory.label")]),
    card(nwt("title"), "new-workspaces", [nwt("label")]),
    card(att("title"), "auto-title", [att("switch.label"), att("model.label")]),
    card(alt("title"), "automations", [alt("concurrency.label"), alt("kept.label")]),
  ],
  "papote/updates": () => [
    card(gs("channel.title"), "ch-h", [gs("channel.stable"), gs("channel.beta")]),
    card(gs("check.title"), "chk-h", []),
    card(gs("install.title"), "inst-h", []),
  ],
  "papote/appearance": () => [
    card(gs("look.theme"), "appearance-theme", [gs("look.colours"), gs("look.theme.light"), gs("look.theme.dark")]),
    card(gs("look.motion"), "appearance-motion", [gs("look.animate")]),
  ],
  "papote/notifications": () => [
    card(ns("dnd.title"), "notifications-dnd", []),
    card(ns("kinds.title"), "notifications-kinds", [ns("kinds.toast"), ns("kinds.sound"), ns("kinds.desktop")]),
    card(ns("sounds.title"), "notifications-sounds", [ns("sounds.volume"), ns("sounds.away")]),
    card(ns("ws.title"), "notifications-workspaces", []),
    card(ns("adv.position"), "nt-position-h", [...Object.values(POSITION_LABELS), ns("adv.positionNote")]),
    card(ns("adv.duration"), "nt-duration-h", [ns("adv.seconds")]),
    card(ns("adv.schedule"), "nt-schedule-h", [ns("adv.through")]),
    card(ns("adv.desktop"), "nt-desktop-h", [ns("adv.showText")]),
  ],
  "workspace/folder": () => [
    card(tw("folder.title"), "workspace-folder", [tw("folder.current"), tw("folder.path")]),
    card(tw("ownFolder.section"), "new-conversations-section", [tw("ownFolder.label")]),
  ],
  "workspace/limits": () => [
    card(tw("cap.title"), "per-turn-cap", [tw("cap.steps"), tw("cap.cost")]),
    card(mss("title"), "message-settings", [mss("messageWaitMinutes.label")]),
    card(cls("title"), "claude-settings", CLAUDE_FIELDS.map((f) => cls(`${f.key}.label`))),
    card(cs("main.title"), "command-settings", commandLabels("main")),
    card(cs("advanced.title"), "command-limits", commandLabels("advanced")),
    card(pl("idle.h"), "idle-stop", [pl("idle.field"), pl("idle.never")]),
    card(gs("retention.title"), "activity-retention", [gs("retention.days.label"), gs("retention.entries.label")]),
  ],
  "workspace/prepared-conversations": () => [
    card(pst("title"), null, [pst("add"), pst("empty.example"), pst("row.places"), pst("row.vars")]),
    card(pst("wand.title"), "pc-wand-title", [pst("wand.newMenu")]),
  ],
  "agents/providers": () => [card(pt("list.label"), "providers", [pt("choice.toAutomatic")])],
  "agents/model-tiers": () => [card(pt("tiers.title"), "tiers", [])],
  "agents/agent-defaults": () => [card(at("general.title"), null, [at("order.label"), at("order.approval.label")])],
  "agents/approval-levels": () => [card(lv("title"), "approval-levels", [lv("try.label"), lv("lockedRows.title")]), card(lv("deny.title"), "always-deny", [])],
  "agents/risk-sizes": () => [card(lv("sizes.title"), "risk-sizes", [])],
  "security/secrets": () => [card(secx("store.h"), "secret-store", []), card(secx("key.h"), "secret-key", []), card(secx("list.h"), "secrets-kept", [])],
  "experimental/features": () => [
    card(xp("list.title"), "experimental-flags", (["remoteMarketplace", "updates", "experimentalPlugins", "mcpServers", "connectedAccounts", "remoteBackend"] as const).map((f) => xp(`${f}.label`))),
  ],
};

function parsed(): unknown {
  try {
    return JSON.parse(placesText);
  } catch {
    // The table is the core's own file: unreadable, the labels and leads are still searched.
    return [];
  }
}

/** Every page's cards' anchors, for the test that each one is drawn on its page. */
export function settingCardAnchors(): [SettingsPageId, string][] {
  return Object.entries(SETTING_CARDS).flatMap(([page, cardsOf]) =>
    cardsOf().flatMap((c): [SettingsPageId, string][] => (c.anchor === null ? [] : [[page as SettingsPageId, c.anchor]])));
}

let index: Map<SettingsPageId, SearchCard[]> | undefined;

/** Each sub-page's cards: its places, then the cards it draws, then its lead. Read on the first search. */
function cards(): Map<SettingsPageId, SearchCard[]> {
  if (index !== undefined) return index;
  const built = placeCards(parsed());
  for (const page of SETTINGS_PAGE_IDS) {
    const lead = pageLead(page, "") ?? OTHER_LEADS[page]?.() ?? null;
    const own = [...(SETTING_CARDS[page]?.() ?? []), ...(lead === null ? [] : [card("", null, [lead])])];
    if (own.length > 0) built.set(page, [...(built.get(page) ?? []), ...own]);
  }
  index = built;
  return built;
}

/** The entries the search reads now: the pages the side list shows, and the plugins added to the workspace. */
export function settingsSearchEntries(gates: PageGates, plugins: readonly { id: string; name: string }[]): SearchEntry[] {
  return searchEntries(gates, { category: categoryLabel, page: pageLabel }, cards(), plugins);
}
