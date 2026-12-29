// The card of a CLI that is found, alike in every CLI provider's tab: whether it can be used, its
// facts, the detection under way, then what is wrong or where Papote's own settings of it are.

import { el, type Child, type ElementNode, type RichPart } from "../view/index.js";
import { providersLink, sentence } from "./shared.js";

/** The words the card needs; a CLI provider's `Strings` has them all. */
export interface CliCardStrings {
  locale: string;
  t(key: "cliHeading" | "found" | "unusable" | "lookingAgain" | "problem", vars?: Record<string, string | number>): string;
  rich(key: "cliSub", parts: Readonly<Record<string, RichPart>>): Child[];
}

/** A fact of a card: its name and its value, a text or a `rich` sentence's children. */
export const fact = (label: string, value: string | readonly Child[], mono = false): ElementNode =>
  el("ui-kv-item", { label, ...(mono ? { mono } : {}) }, typeof value === "string" ? [value] : [...value]);

/** The card's body; `problem` is why the CLI found cannot be used, null when it can; `looking` while a Refresh detects it again. */
export function foundCli(s: CliCardStrings, facts: ElementNode[], o: { problem: string | null; looking: boolean }): ElementNode {
  const usable = o.problem === null;
  return el("ui-stack", { gap: 3 }, [
    el("ui-row", { gap: 2, wrap: true }, [
      el("ui-status", { state: "succeeded" }, [s.t("found")]),
      ...(usable ? [] : [el("ui-status", { state: "warning" }, [s.t("unusable")])]),
    ]),
    el("ui-kv", { label: s.t("cliHeading") }, facts),
    ...(o.looking ? [el("ui-spinner", { label: s.t("lookingAgain") })] : []),
    usable
      ? el("ui-text", { size: "small", emphasis: "low" }, s.rich("cliSub", { providers: providersLink(s.locale) }))
      : el("ui-text", { tone: "warning" }, [sentence(s.t("problem", { problem: o.problem ?? "" }))]),
  ]);
}
