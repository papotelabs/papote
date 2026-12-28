// The Updates strip's words (mockup settings-marketplace's `.mk-strip`: "2 updates · Git 2.4.1 →
// 2.5.0 · Security 1.7.2 → 1.8.0, a security fix · each from the source it was installed from",
// "Update both"), and the Settings list's count. Pure, so tested without a page.

import type { UpdateOffer } from "@bindings/UpdateOffer";
import { listText } from "./catalog";
import type { PapoteUpdate } from "./papoteUpdateItem";
import { ux, uxCount } from "./pluginUpdateStrings";

/** "Git 2.4.1 → 2.5.0", ", a security fix", ", 2.4.1 withdrawn by its source" or ", applied by the update policy" after it. */
export function offerText(offer: UpdateOffer, name: string): string {
  const item = ux("strip.item", { name, from: offer.installed, to: offer.offered });
  if (offer.activeYanked) return ux("strip.yanked", { item, from: offer.installed });
  const marked = offer.security ? ux("strip.security", { item }) : item;
  // The policy applies it by itself (D22): the bell tells when it has.
  return offer.automatic ? ux("strip.automatic", { item: marked }) : marked;
}

/**
 * The strip's line: Papote's own update first (installed last), each offer, where they come from,
 * and those that need a review alone. Papote's alone: "the plugins are up to date" when their
 * updates are read (`pluginsRead`: plugin updates on).
 */
export function stripLine(
  offers: readonly UpdateOffer[],
  nameOf: (plugin: string) => string,
  review: (o: UpdateOffer) => boolean,
  papote: PapoteUpdate | null = null,
  pluginsRead = true,
): string {
  if (papote !== null && offers.length === 0) {
    const alone = [ux("strip.papoteAlone", { from: papote.from, to: papote.to }), ux("strip.papoteRestarts")];
    if (pluginsRead) alone.push(ux("strip.pluginsUpToDate"));
    return alone.join(" · ");
  }
  const parts = papote === null ? [] : [ux("strip.papote", { from: papote.from, to: papote.to })];
  parts.push(
    ...offers.map((o) => offerText(o, nameOf(o.plugin))),
    ux(papote === null ? "strip.from" : "strip.fromPlugins"),
  );
  const reviewed = offers.filter(review).map((o) => nameOf(o.plugin));
  if (reviewed.length > 0) parts.push(uxCount("strip.review", reviewed.length, { names: listText(reviewed) }));
  return parts.join(" · ");
}

/** Update, Update both or Update all, by how many Update all would take. */
export function updateAllLabel(count: number): string {
  if (count <= 1) return ux("strip.updateOne");
  return count === 2 ? ux("strip.updateBoth") : ux("strip.updateAll");
}

/**
 * The Advanced › On demand line: when a source was last read (`read`, the rows' latest) or
 * checked for updates (`checkedAt`), and, only once the update check ran, how many updates it
 * found, dated by that check, never by a row's later read.
 */
export function checkedLine(read: number | null, checkedAt: number | null, count: number, ago: (ms: number) => string): string {
  if (checkedAt === null) return read === null ? ux("chk.never") : ux("chk.read", { ago: ago(read) });
  if (read !== null && read > checkedAt) {
    return count === 0
      ? ux("chk.later.zero", { ago: ago(read), checked: ago(checkedAt) })
      : uxCount("chk.later", count, { ago: ago(read), checked: ago(checkedAt) });
  }
  const at = ago(checkedAt);
  return count === 0 ? ux("chk.last.zero", { ago: at }) : uxCount("chk.last", count, { ago: at });
}

/**
 * Update all's title: with Papote, "Update Papote and 3 plugins?" or "Update Papote?" when no
 * plugin is taken; else "Update 3 plugins?", "These updates add permissions" while none is allowed.
 */
export function allTitle(taken: number, asking: number, papote: boolean): string {
  if (papote) return taken > 0 ? uxCount("all.titleBoth", taken) : ux("all.titlePapote");
  if (taken > 0) return uxCount("all.title", taken);
  return asking > 0 ? uxCount("all.askTitle", asking) : ux("strip.label");
}

/** Update all's button: "Update <n>", Papote counted; Papote alone, "Update and restart". */
export function allConfirmLabel(taken: number, papote: boolean): string {
  if (papote && taken === 0) return ux("all.confirmRestart");
  return uxCount("all.confirm", Math.max(taken + (papote ? 1 : 0), 1));
}
