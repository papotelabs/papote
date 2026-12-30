// The Docker tab's states that stand in the place of a list, drawn one way on Containers and on
// Connections (wiki: UI guidelines › Patterns, Whole-tab states): Docker not set up, the engine
// stopped, a first read under way. Not set up and stopped are states, not failures: a `ui-empty`
// with the container icon, no danger tone, and for not set up the one link that cures it. Also
// the quiet link to a workspace file the Files view lists.

import { el, type ElementNode } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import type { Strings } from "./strings.ts";

/** Settings › Docker, at the Docker command setting (the shell rings the row a fragment names). */
const SETTINGS = "papote:settings/plugins/docker#setting-command";
/** Docker's store page, at Detect again, which grants a program installed since the plugin was added. */
const DETECT = "papote:settings/marketplace/docker#detect-programs";

/** What `containers` and `connections` answer when the engine lists nothing. */
export interface EngineDown {
  state: "missing" | "unavailable";
  message: string;
}

/**
 * The engine's state in the place of the list. Stopped: Docker's own words say how to start it
 * (the header has Start engine). Not set up: the one step that cures it, by what the backend's
 * message tells: a Docker command setting naming another program is changed in Settings; a program
 * not granted or not found is granted by Detect again on Docker's Marketplace page, once installed.
 */
export function engineDown(w: Strings, down: EngineDown): ElementNode {
  if (down.state === "unavailable") return el("ui-empty", { title: w.t("engine.downTitle"), text: plain(down.message), icon: "container" });
  const [text, href, label] = down.message.includes("Docker command setting")
    ? [w.t("engine.badSetting"), SETTINGS, w.t("engine.badSettingLink")]
    : [w.t("engine.notFound"), DETECT, w.t("engine.notFoundLink")];
  return el("ui-empty", { title: w.t("engine.missingTitle"), text, icon: "container" }, [el("ui-link", { href }, [label])]);
}

/** A first read under way, with nothing to show yet: `what` is "Reading the …". A read made again keeps the old content instead. */
export function pending(what: string): ElementNode {
  return el("ui-empty", { title: what }, [el("ui-spinner", { label: what })]);
}

/** A workspace file's path as a quiet link to it in Files: it names a row, it must not outweigh the row. */
export function fileLink(path: string): ElementNode {
  return el("ui-link", { href: `file:${path}`, emphasis: "low" }, [plain(path)]);
}
