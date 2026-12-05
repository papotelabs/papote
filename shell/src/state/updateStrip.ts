// The Updates strip's words (mockup settings-marketplace's `.mk-strip`: "2 updates · Git 2.4.1 →
// 2.5.0 · Security 1.7.2 → 1.8.0, a security fix · each from the source it was installed from",
// "Update both"), and the Settings list's count. Pure, so tested without a page.

import type { UpdateOffer } from "@bindings/UpdateOffer";
import { listText } from "./sourceRows";
import { ux, uxCount } from "./pluginUpdateStrings";

/** "Git 2.4.1 → 2.5.0", ", a security fix", ", 2.4.1 withdrawn by its source" or ", applied by the update policy" after it. */
export function offerText(offer: UpdateOffer, name: string): string {
  const item = ux("strip.item", { name, from: offer.installed, to: offer.offered });
  if (offer.activeYanked) return ux("strip.yanked", { item, from: offer.installed });
  const marked = offer.security ? ux("strip.security", { item }) : item;
  // The policy applies it by itself (D22): the bell tells when it has.
  return offer.automatic ? ux("strip.automatic", { item: marked }) : marked;
}

/** The strip's line: each offer, where they come from, and those that need a review alone. */
export function stripLine(offers: readonly UpdateOffer[], nameOf: (plugin: string) => string, review: (o: UpdateOffer) => boolean): string {
  const parts = offers.map((o) => offerText(o, nameOf(o.plugin)));
  parts.push(ux("strip.from"));
  const reviewed = offers.filter(review).map((o) => nameOf(o.plugin));
  if (reviewed.length > 0) parts.push(uxCount("strip.review", reviewed.length, { names: listText(reviewed) }));
  return parts.join(" · ");
}

/** Update, Update both or Update all, by how many Update all would take. */
export function updateAllLabel(count: number): string {
  if (count <= 1) return ux("strip.updateOne");
  return count === 2 ? ux("strip.updateBoth") : ux("strip.updateAll");
}

/** The Advanced › On demand line: when a source was last checked and how many updates there are. */
export function checkedLine(checkedAt: number | null, count: number, ago: (ms: number) => string): string {
  if (checkedAt === null) return ux("chk.never");
  const at = ago(checkedAt);
  return count === 0 ? ux("chk.last.zero", { ago: at }) : uxCount("chk.last", count, { ago: at });
}
