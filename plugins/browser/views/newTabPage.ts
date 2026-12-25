// The new-tab page (mockup 2b): a search or address box and the recent sites. Agents' pages are
// not listed: they are always open as tabs.

import { el, text, type ElementNode } from "@papote/plugin/view";
import type { Words } from "./strings.ts";

/** The page, built fresh each time the sites change; `open` gets the address typed or the site chosen. */
export function newTabPage(w: Words, sites: readonly { host: string; url: string }[], open: (address: string) => void): ElementNode<"ui-stack"> {
  const search = el("ui-text-field", { label: w.t("ntSearch"), labelHidden: true, placeholder: w.t("ntSearch"), value: "", search: true, autoFocus: true }, [], {
    submit: (e) => { open(e.value); },
  });
  const chips = sites.map((site) => el("ui-chip", { icon: "globe", label: site.host }, [], { press: () => { open(site.url); } }));
  return el("ui-stack", { gap: 4, align: "center", pad: 6 }, [
    el("ui-heading", { level: 2 }, [text(w.t("ntTitle"))]),
    search,
    el("ui-heading", { level: 3, emphasis: "low" }, [text(w.t("ntRecent"))]),
    chips.length > 0
      ? el("ui-row", { gap: 2, wrap: true }, chips)
      : el("ui-text", { emphasis: "low" }, [text(w.t("ntNoRecent"))]),
    el("ui-text", { emphasis: "low", size: "small" }, [text(w.t("ntAgents"))]),
  ]);
}
