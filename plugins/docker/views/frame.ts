// The Docker tab's tree, built once per page and patched after. Each part (the header, the tabs,
// the page's toolbar, the actions under way, the page, the log pane, the dialog or menu above the
// tab) is a `Region` replaced alone, and only when its key (what it shows, as JSON) changed. So a
// poll that read the same thing sends nothing, and the splitter, the scroll boxes and the graph
// are never drawn anew by a read: they keep their size, their place and their view. The whole tree
// is built again only when `key` changes: another page, the log pane opened, closed or on another
// container, another locale.
//
// The scroll boxes stay where they fill (wiki: UI guidelines › Patterns): the one scroll box is a
// child of the column under the root, or each side of the splitter is a scroll box of its own. Each
// carries a `keep`, as the splitter does, so the shell gives them back after a restart too.

import { ROOT_ID, Region, el, insert, remove, send, type Child, type ElementNode, type MutationRecord } from "@papote/plugin/view";

/** One part of the tab: what it shows (compared as is) and how to build it; null builds nothing. */
export interface Part {
  key: string;
  build: () => Child | null;
}

export interface FrameParts {
  /** What needs a new tree (the page, the log pane's container, the locale). */
  key: string;
  /** The page shown: the name its scroll box is kept under. */
  page: string;
  labels: { page: string; pane: string; log: string };
  header: Part;
  strip: Part;
  bar: Part;
  /** The actions under way or just ended, above the page. */
  rows: Part;
  body: Part;
  /** The log pane beside the page, with its container's id; null when closed. */
  log: (Part & { id: string }) | null;
  /** Above the tab: a confirmation, a dialog or a menu. */
  overlay: Part;
}

type Name = "header" | "strip" | "bar" | "rows" | "body" | "log" | "overlay";

export class Frame {
  private key: string | null = null;
  private regions = new Map<Name, Region>();

  /** Shows `p`: a new tree when its key changed, then each part whose key changed. */
  draw(p: FrameParts): void {
    const records: MutationRecord[] = p.key === this.key ? [] : this.build(p);
    const parts: [Name, Part | null][] = [["header", p.header], ["strip", p.strip], ["bar", p.bar], ["rows", p.rows], ["body", p.body], ["log", p.log], ["overlay", p.overlay]];
    for (const [name, part] of parts) {
      const region = this.regions.get(name);
      if (region && part) records.push(...region.show([part.key], part.build));
    }
    if (records.length > 0) send(...records);
  }

  private build(p: FrameParts): MutationRecord[] {
    const had = this.key !== null;
    this.key = p.key;
    const region = (name: Name, gap: 0 | 2 = 0): ElementNode => {
      const r = new Region({ gap });
      this.regions.set(name, r);
      return r.node;
    };
    this.regions.clear();
    // No gap here: an empty rows region would still take one above the body. The rows part carries
    // its own space below it when it shows something (tab.ts).
    const main = el("ui-stack", { gap: 0, pad: 3 }, [region("rows"), region("body")]);
    const pageBox = el("ui-scroll", { label: p.labels.page, keep: `scroll:${p.page}` }, [main]);
    const content = p.log
      ? el("ui-splitter", { label: p.labels.pane, value: 55, min: 30, max: 75, keep: "logs" }, [
          pageBox,
          el("ui-scroll", { label: p.labels.log, keep: `log:${p.log.id}` }, [region("log")]),
        ])
      : pageBox;
    const root = el("ui-stack", { gap: 0 }, [region("header"), region("strip"), region("bar"), content]);
    const overlay = region("overlay");
    return [...(had ? [remove(ROOT_ID, 1), remove(ROOT_ID, 0)] : []), insert(ROOT_ID, 0, root), insert(ROOT_ID, 1, overlay)];
  }
}
