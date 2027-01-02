// The Docker tab's log pane, beside the containers: its header (the container, Read again, Close),
// then the lines. The place docker.log: the wand ("Debug with agent", a prepared conversation with
// the docker engineer) and a right-click carry the container and the end of its log; no log yet,
// no facts. The state stays in `tab.ts`.

import { el, notLoaded, type Child, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import { plain } from "./answers.ts";
import { LOG_MENU, logFacts, type Container, type LogLine } from "./model.ts";
import type { Strings } from "./strings.ts";

export interface LogPane {
  of: Container;
  /** The lines read; null while reading, or when the read failed (`failed`). */
  lines: LogLine[] | null;
  failed: boolean;
  busy: boolean;
  reload(): void;
  close(): void;
}

export function logPane(w: Strings, p: LogPane): ElementNode {
  const { of, lines: read } = p;
  // On a box around the header, which takes no `menu` itself.
  const menu = read && read.length > 0 ? { menu: LOG_MENU, menuContext: logFacts(of, read) } : {};
  const items: ToolbarItem[] = [
    { key: "reload", label: w.t("log.reload"), icon: "rotate-cw", iconOnly: true, disabled: p.busy },
    { key: "close", label: w.t("log.close"), icon: "x", iconOnly: true },
  ];
  const head = el("ui-stack", { gap: 0, ...menu }, [
    el("ui-page-header", { title: w.t("log.title", { name: plain(of.name) }), icon: "scroll-text" }, [
      el("ui-page-toolbar", { label: w.t("log.label"), overflowLabel: w.t("log.more"), items }, [], {
        press: ({ key }) => {
          if (key === "reload") p.reload();
          else if (key === "close") p.close();
        },
      }),
    ]),
  ]);
  const lines: Child[] = [];
  if (!read) lines.push(p.failed ? notLoaded(w.t("notLoaded.log"), { label: w.t("retry"), run: () => p.reload() }) : el("ui-spinner", { label: w.t("reading.log") }));
  else if (read.length === 0) lines.push(el("ui-text", { size: "small" }, [w.t("log.empty")]));
  for (const line of read ?? []) lines.push(el("ui-text", { size: "small", tone: line.stream === "stderr" ? "warning" : "neutral" }, [plain(line.text) || " "]));
  return el("ui-stack", { gap: 0 }, [head, el("ui-stack", { gap: 0, pad: 3 }, lines)]);
}
