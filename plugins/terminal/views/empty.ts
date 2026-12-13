// What the Terminal tab draws in place of the screen with no session to show (wiki: Terminal
// plugin, The Terminal tab): "Reading…" before the first listing, then a New button for the default
// profile, or why there is none.

import { el, type ElementNode } from "@papote/plugin/view";
import { defaultProfile, type Profile } from "./model.ts";
import type { Strings } from "./strings.ts";

/** The empty state: `listed` says the sessions were read; `start` starts a session of a profile. */
export function emptyState(listed: boolean, profiles: readonly Profile[], words: Strings, start: (profile: string) => void): ElementNode<"ui-empty"> {
  if (!listed) return el("ui-empty", { icon: "terminal", title: words.t("title"), text: words.t("reading") });
  const first = defaultProfile(profiles);
  if (!first) return el("ui-empty", { icon: "terminal", title: words.t("empty.title"), text: words.t("empty.noProfile") });
  return el("ui-empty", { icon: "terminal", title: words.t("empty.title"), text: words.t("empty.text", { profile: first.name }) }, [
    el("ui-button", { tone: "primary", icon: "plus" }, [words.t("newTerminal")], { press: () => { start(first.id); } }),
  ]);
}
