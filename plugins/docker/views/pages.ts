// Parts of the Docker tab drawn from what the tab passes: its header (Docker, Read again, the
// engine's button), its tabs, the Files page, and what the address says is shown. The state stays
// in `tab.ts`.

import { el, type Child, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import { composeRows, dockerfileRow } from "./rows.ts";
import type { Containers, DockerFiles, UpRun } from "./model.ts";
import type { Strings } from "./strings.ts";

export const TABS = ["files", "containers", "connections"] as const;
export type Tab = (typeof TABS)[number];

/**
 * What the address shows: the page (`path[0]`, Containers by default) and, on Containers, the
 * container whose log is open (`?logs=<id>`, null: none), read as untrusted.
 */
export function addressOf(context: unknown): { tab: Tab; logs: string | null } {
  const c = typeof context === "object" && context !== null ? (context as { path?: unknown; query?: unknown }) : {};
  const first = Array.isArray(c.path) ? c.path[0] : undefined;
  const tab = TABS.find((t) => t === first) ?? "containers";
  const logs = typeof c.query === "object" && c.query !== null ? (c.query as { logs?: unknown }).logs : undefined;
  return { tab, logs: tab === "containers" && typeof logs === "string" && logs !== "" ? logs : null };
}

/** The engine's action in the header: Start when the containers could not be listed, Stop when they were. */
export function engineItem(containers: Containers | null, busy: boolean): ToolbarItem | null {
  if (!containers || containers.state === "missing") return null;
  if (containers.state !== "available") return { key: "engineStart", label: "Start engine", icon: "power", tone: "primary", disabled: busy };
  return { key: "engineStop", label: "Stop engine", icon: "power", danger: true, disabled: busy, show: "auto" };
}

/** The tab's header: Docker, Read again and the engine's button; `press` gets the item's key. */
export function header(w: Strings, busy: boolean, engine: ToolbarItem | null, press: (key: string) => void): ElementNode {
  const items: ToolbarItem[] = [{ key: "refresh", label: busy ? w.t("head.reading") : w.t("head.refresh"), icon: "rotate-cw", disabled: busy }];
  if (engine) items.push(engine);
  return el("ui-page-header", { title: w.t("title"), icon: "container" }, [
    el("ui-page-toolbar", { label: w.t("head.label"), overflowLabel: w.t("head.more"), items }, [], { press: ({ key }) => press(key) }),
  ]);
}

/** The tabs of the three pages. */
export function tabStrip(w: Strings, current: Tab, select: (tab: Tab) => void): ElementNode {
  const tabs = TABS.map((key) => el("ui-tab", { key, label: w.t(`tab.${key}`), current: current === key }));
  return el("ui-stack", { padInline: 3, padBlock: 1 }, [
    el("ui-tabs", { label: w.t("title"), collapse: true }, tabs, {
      select: ({ key }) => {
        const next = TABS.find((t) => t === key);
        if (next !== undefined) select(next);
      },
    }),
  ]);
}

/** The Files page once read: the compose files with Up, then the Dockerfiles. */
export function filesPage(w: Strings, files: DockerFiles, ups: UpRun[], busy: boolean, askUp: (file: string) => void): Child[] {
  const out: Child[] = [];
  for (const problem of files.problems) out.push(el("ui-text", { size: "small", tone: "warning" }, [plain(problem)]));
  if (files.dockerfiles.length === 0 && files.composeFiles.length === 0) {
    out.push(el("ui-empty", { title: w.t("files.none"), text: w.t("files.noneText") }));
    return out;
  }
  out.push(el("ui-heading", { level: 3 }, [w.t("files.compose")]));
  for (const compose of files.composeFiles) {
    out.push(...composeRows(w, compose, ups.some((u) => u.file === compose.path && u.state === "running"), busy, () => askUp(compose.path)));
  }
  out.push(el("ui-divider", {}), el("ui-heading", { level: 3 }, [w.t("files.dockerfiles")]));
  for (const file of files.dockerfiles) out.push(dockerfileRow(w, file));
  return out;
}
