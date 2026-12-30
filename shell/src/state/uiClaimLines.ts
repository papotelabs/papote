// What a power plugin takes of Papote's own interface, in words (wiki: Plugin sandbox › Changing the interface): the
// warning line, then one line per kind of claim of its `UiClaims` (views run in Papote's window,
// views replaced or wrapped, places it puts views, style sheets, hooks, embedded origins), for
// the add card, the Add confirmation and the store page; and an update's new claims
// (`PowerChanges.uiAdded`) for its review. Pure, so the words are tested without a page.
//
// The claims come from the core (`PlannedPlugin`, `AddPluginData`, `PluginDetails`); a card
// written before them has none, so they are read defensively and the lines left out.

import type { UiClaims } from "@bindings/UiClaims";
import type { UiPlace } from "@bindings/UiPlace";
import { isRecord } from "../api/patch";
import { INJECT_PLACES, REPLACEABLE_VIEWS } from "../plugins/takeover";

/** The warning a power plugin with any claim on the interface gets. */
export const UI_CLAIMS_LINE = "Power plugin: can change Papote's interface";

/** What each hook lets its page code follow, as the person reads it. */
const HOOK_WORDS: Record<string, string> = {
  navigation: "the address",
  workspaces: "the workspaces",
  tabs: "the workspace's tabs",
  conversations: "the conversations",
  theme: "the theme",
  commands: "the commands and shortcuts",
};

/** One line of the list: its kind (`data-ui-claim`) and its words. */
export interface ClaimLine {
  key: "pages" | "replaces" | "injects" | "styles" | "hooks" | "frames";
  text: string;
}

/** A list of text of the claims, none when absent or unreadable. */
function texts(value: unknown): string[] {
  return Array.isArray(value) ? (value as unknown[]).filter((v): v is string => typeof v === "string" && v !== "") : [];
}

/** The `ui` claims of a plan, card or store page; null when absent, unreadable or empty. */
export function uiClaimsOf(value: unknown): UiClaims | null {
  if (!isRecord(value)) return null;
  const claims: UiClaims = {
    pageViews: texts(value.pageViews),
    replaces: texts(value.replaces),
    injects: texts(value.injects),
    styles: texts(value.styles),
    hooks: texts(value.hooks),
    frames: texts(value.frames),
  };
  return Object.values(claims).some((list) => list.length > 0) ? claims : null;
}

/** A view id's words (`the status bar`), or a component's (`the ui-chart component`). */
export function targetWords(target: string): string {
  const view = REPLACEABLE_VIEWS.find((v) => v.id === target);
  return view ? view.label : `the ${target} component`;
}

/** A place's words (`the end of the top bar`), or the place as written. */
export function placeWords(place: string): string {
  return Object.hasOwn(INJECT_PLACES, place) ? INJECT_PLACES[place as UiPlace] : place;
}

/** `shell.statusBar (wrap)` as `the status bar (wraps it)`. */
function replaceWords(claim: string): string {
  const read = /^(.*) \((replace|wrap)\)$/.exec(claim);
  const target = read?.[1] ?? claim;
  const how = read?.[2] === "wrap" ? "wraps it" : "replaces it";
  return `${targetWords(target)} (${how})`;
}

/** `navigation: write` as `the address (reads and changes)`. */
function hookWords(claim: string): string {
  const [name = "", access = ""] = claim.split(":").map((p) => p.trim());
  const what = Object.hasOwn(HOOK_WORDS, name) ? (HOOK_WORDS[name] ?? name) : name;
  return `${what} (${access === "write" ? "reads and changes" : "reads"})`;
}

/** One sentence per kind of claim, in a fixed order; none for no claim. */
export function uiClaimLines(claims: UiClaims | null): ClaimLine[] {
  if (claims === null) return [];
  const out: ClaimLine[] = [];
  if (claims.pageViews.length > 0) out.push({ key: "pages", text: `Runs its views in Papote's own window, with every web API: ${claims.pageViews.join(", ")}.` });
  if (claims.replaces.length > 0) out.push({ key: "replaces", text: `Draws instead of Papote's own: ${claims.replaces.map(replaceWords).join(", ")}.` });
  if (claims.injects.length > 0) out.push({ key: "injects", text: `Places its own views in ${claims.injects.map(placeWords).join(", ")}.` });
  if (claims.styles.length > 0) out.push({ key: "styles", text: `Restyles Papote with its style sheets: ${claims.styles.join(", ")}.` });
  if (claims.hooks.length > 0) out.push({ key: "hooks", text: `Follows or drives ${claims.hooks.map(hookWords).join(", ")}.` });
  if (claims.frames.length > 0) out.push({ key: "frames", text: `Embeds pages from ${claims.frames.join(", ")}.` });
  return out;
}

/** One new claim of an update (`replace:shell.statusBar`, `hook:theme:write`…) in words. */
export function uiAddedWords(claim: string): string {
  const cut = claim.indexOf(":");
  const kind = cut === -1 ? claim : claim.slice(0, cut);
  const rest = cut === -1 ? "" : claim.slice(cut + 1);
  switch (kind) {
    case "page":
      return `runs the view ${rest} in Papote's window`;
    case "replace":
      return `draws ${targetWords(rest)} instead of Papote`;
    case "inject": {
      const [place = "", id = ""] = rest.split(":");
      return `places the view ${id} in ${placeWords(place)}`;
    }
    case "style":
      return `adds the style sheet ${rest}`;
    case "hook":
      return `${rest.endsWith(":write") ? "drives" : "follows"} ${hookWords(rest).replace(/ \(.*\)$/, "")}`;
    case "frame":
      return `embeds pages from ${rest}`;
    default:
      return claim;
  }
}

/** An update's new claims as one list of words; empty when it gains none. */
export function uiAddedText(uiAdded: unknown): string {
  return texts(uiAdded).map(uiAddedWords).join(", ");
}
