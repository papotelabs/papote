// The Marketplace's cards with the sources' listing laid over them (wiki: Updates and distribution
// › Priority, shadowing and the card): one card per plugin id. A plugin this Papote has found (a
// local folder's, an installed one) keeps its card, which the listing only adds to ("Also in…",
// "Also available from…", an update, a stale source); a plugin a source lists and nothing here
// has gets a card of its own. Also what a source filter, the count line and the notices need.
// Pure, so the rules are tested without a page.

import type { InstallOrigin } from "@bindings/InstallOrigin";
import type { PluginOrigin } from "@bindings/PluginOrigin";
import type { RemoteInstalled } from "@bindings/RemoteInstalled";
import type { RemoteOffer } from "@bindings/RemoteOffer";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import type { SourceState } from "@bindings/SourceState";
import type { SourceView } from "@bindings/SourceView";
import type { Choice } from "../ui/lib/fields";
import { mx } from "./marketStrings";
import { compareText } from "./compare";

/** A card's group when no saved source is behind it: a local folder's plugin, from a file, recovered. */
export const LOCAL_GROUP = "local";
export const FILE_GROUP = "file";
/** Not a source id: a saved id is a slug, which never starts with a colon. */
export const RECOVERED_GROUP = ":recovered";

/** What the sources say of a card's plugin. */
export interface RemoteFacts {
  /** The source whose card the listing shows: by priority, or the plugin's own when installed from it. */
  source: string;
  /** That source's listed version: offered, or its newest when none fits. */
  version: string;
  /** When that version was published (Recently updated); null sorts last. */
  published: number | null;
  /** That version fits this Papote: Add is off otherwise. */
  compatible: boolean;
  /** The Papote range that version asks for, when it says. */
  papote: string | null;
  hasLogo: boolean;
  /** Listed from the last index of a source with a problem, for it is installed from there. */
  stale: boolean;
  /** "Also in <source> <version>": the other offers, in priority order. */
  also: RemoteOffer[];
  /** Row 202 D4: a plugin installed from a file that a source offers too. */
  availableFrom: RemoteOffer | null;
  /** The version its own source offers above the installed one (step 10 acts on it). */
  update: string | null;
  /** Something of it is installed in this Papote. */
  installed: boolean;
  /**
   * Papote's team reviewed it: the server sets it only for a plugin of the Papote catalogue. For a
   * found copy, only when it is the very version its own source signed (signedCopy).
   */
  reviewed: boolean;
  /** A found copy's publisher as its own source's signed record names it (signedCopy); null otherwise, and for a listed card. */
  signedPublisher: string | null;
}

/** The group a found plugin's card counts in: its saved source, a local folder, a file. */
export function groupOf(origin: PluginOrigin | undefined): string {
  if (origin?.kind !== "installed") return LOCAL_GROUP;
  return installGroup(origin.origin);
}

function installGroup(origin: InstallOrigin): string {
  switch (origin.kind) {
    case "file":
      return FILE_GROUP;
    case "source":
      return origin.id;
    case "recovered":
      return RECOVERED_GROUP;
  }
}

/** The listing's own offer of the version it lists, its review with it. */
const offerOf = (r: RemotePlugin): RemoteOffer => ({ source: r.source, version: r.version, compatible: r.compatible, ...(r.reviewed === true ? { reviewed: true } : {}) });

function factsBase(r: RemotePlugin): Omit<RemoteFacts, "also" | "availableFrom" | "update" | "stale" | "reviewed" | "signedPublisher"> {
  return {
    source: r.source,
    version: r.version,
    published: r.published,
    compatible: r.compatible,
    papote: r.papote,
    hasLogo: r.hasLogo,
    installed: r.installed !== null,
  };
}

/**
 * What the listing says of the found copy shown, when that copy is the installed version its own
 * source signed: it runs installed from a source, which is the source of `r.installed`, at the
 * same version (`version`, the copy's: the two snapshots can refresh at different times). Null for
 * a local folder's copy (even one hiding that install), a file, a recovered one, another source
 * or another version: the listing's review and publisher are then not this copy's.
 */
export function signedCopy(origin: PluginOrigin | undefined, r: RemotePlugin, version: string): RemoteInstalled | null {
  const installed = r.installed;
  if (installed === null || origin?.kind !== "installed" || origin.origin.kind !== "source") return null;
  const own = installed.origin;
  return own.kind === "source" && own.id === origin.origin.id && installed.version === version ? installed : null;
}

/** What the listing adds to a found plugin's card, by where its running copy (at `version`) came from. */
export function foundFacts(origin: PluginOrigin | undefined, r: RemotePlugin, version: string): RemoteFacts {
  const signed = signedCopy(origin, r, version);
  const base = { ...factsBase(r), reviewed: signed?.reviewed === true, signedPublisher: signed?.publisher?.trim() || null };
  const update = r.installed?.update ?? null;
  if (origin?.kind === "installed") {
    const o = origin.origin;
    if (o.kind === "source") {
      // Its own source's card is the card: the others are "Also in", never an update.
      const own = r.source === o.id;
      const also = own ? r.offers : [offerOf(r), ...r.offers].filter((x) => x.source !== o.id);
      return { ...base, also, availableFrom: null, update: own ? update : null, stale: own && r.stale };
    }
    // A file (or a recovered record): a source never replaces it on its own.
    return { ...base, also: [], availableFrom: r.stale ? null : offerOf(r), update: null, stale: false };
  }
  // A local folder's copy runs: whatever the sources list is "Also in".
  return { ...base, also: r.stale ? r.offers : [offerOf(r), ...r.offers], availableFrom: null, update, stale: r.stale };
}

/** The facts of a plugin only a source lists. */
export function listedFacts(r: RemotePlugin): RemoteFacts {
  return { ...factsBase(r), reviewed: r.reviewed === true, signedPublisher: null, also: r.offers, availableFrom: null, update: r.installed?.update ?? null, stale: r.stale };
}

/** Every group a card can be found under by the source filter: its own, then each source offering it. */
export function groupsOf(card: { source: string; remote: RemoteFacts | null }): string[] {
  const r = card.remote;
  if (r === null) return [card.source];
  const out = [card.source, ...r.also.map((o) => o.source)];
  if (r.availableFrom !== null) out.push(r.availableFrom.source);
  if (!out.includes(r.source) && !r.stale) out.push(r.source);
  return out;
}

/** A source with a problem: listed in a notice, its option off in the filter. */
export type ProblemState = Extract<SourceState, "unreachable" | "expired" | "untrusted">;

export function problemOf(view: SourceView): ProblemState | null {
  if (!view.enabled) return null;
  return view.state === "unreachable" || view.state === "expired" || view.state === "untrusted" ? view.state : null;
}

/** The enabled saved sources with a problem, in priority order: a notice each. */
export function problemSources(sources: readonly SourceView[]): SourceView[] {
  return sources.filter((s) => problemOf(s) !== null);
}

/** A group's name as the count line and the empty line say it. */
export function groupName(group: string, sources: readonly SourceView[]): string {
  if (group === LOCAL_GROUP) return mx("group.local");
  if (group === FILE_GROUP) return mx("group.file");
  if (group === RECOVERED_GROUP) return mx("group.recovered");
  return sources.find((s) => s.id === group)?.name ?? group;
}

/** A source's name, or its id when it is no longer saved. */
export function sourceName(id: string, sources: readonly SourceView[]): string {
  return sources.find((s) => s.id === id)?.name ?? id;
}

/**
 * How many cards each group has, in the order the count line names them: the saved sources by
 * priority, then local folders, from a file, recovered; a group with no card is left out.
 */
export function groupCounts(cards: readonly { source: string }[], sources: readonly SourceView[]): { group: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const c of cards) counts.set(c.source, (counts.get(c.source) ?? 0) + 1);
  const order = [...sources.map((s) => s.id), LOCAL_GROUP, FILE_GROUP, RECOVERED_GROUP];
  const known = order.filter((g) => counts.has(g)).map((group) => ({ group, count: counts.get(group) ?? 0 }));
  // A source removed since: its installed plugins still count, last.
  const rest = [...counts.keys()].filter((g) => !order.includes(g)).sort(compareText);
  return [...known, ...rest.map((group) => ({ group, count: counts.get(group) ?? 0 }))];
}

/** Why a saved source's option is off, or null when it can be picked. */
function offReason(s: SourceView): "unreachable" | "expired" | "untrusted" | "off" | "not-configured" | null {
  if (!s.enabled || s.state === "off") return "off";
  if (s.state === "not-configured") return "not-configured";
  return problemOf(s);
}

/**
 * The source filter's options: All, the saved sources in priority order (off with why when they
 * list nothing new), then where a plugin came from without a saved source (mockup: two groups).
 */
export function sourceChoices(sources: readonly SourceView[]): Choice[] {
  const saved = sources
    .filter((s) => !s.derived && s.kind !== "local-folder")
    .map((s): Choice => {
      const why = offReason(s);
      return { value: s.id, label: why === null ? s.name : mx(`filter.${why}`, { name: s.name }), disabled: why !== null, group: mx("filter.saved") };
    });
  const notSaved = mx("filter.notSaved");
  return [
    { value: "all", label: mx("filter.all") },
    ...saved,
    { value: LOCAL_GROUP, label: mx("filter.local"), group: notSaved },
    { value: FILE_GROUP, label: mx("filter.file"), group: notSaved },
  ];
}

/** The filter's value as kept: one of its options, else All (a source removed while picked). */
export function validSource(value: string, choices: readonly Choice[]): string {
  return choices.some((c) => c.value === value && c.disabled !== true) ? value : "all";
}

/** The sources a search ran over (healthy, on), and those it skipped with why, for the empty line. */
export function searchedSources(sources: readonly SourceView[]): { searched: string[]; skipped: { name: string; why: "unreachable" | "expired" | "untrusted" | "off" }[] } {
  const searched: string[] = [];
  const skipped: { name: string; why: "unreachable" | "expired" | "untrusted" | "off" }[] = [];
  for (const s of sources) {
    if (s.kind === "local-folder" || s.derived) continue;
    const why = offReason(s);
    if (why === null) searched.push(s.name);
    else if (why !== "not-configured") skipped.push({ name: s.name, why });
  }
  return { searched, skipped };
}

/** The badge Papote's root grants (row 203 D13): drawn in the accent, any other in the custom colour. */
export const PAPOTE_BADGE = "Papote";
