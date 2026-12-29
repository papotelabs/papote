// A `ui-tab`'s second mark (an agent's session in the Terminal plugin): the prop as the shell reads
// it (tabMarkOf), the tab's tooltip and accessible name (tabStrings.ts), the tree taking it, and
// the strip drawing the pill after the label, its text plain and cut at 10rem, hidden from readers
// (its padding: tabsFit.test.ts).

import { describe, expect, it } from "vitest";
import { tabMarkOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";
import { tabText, tabTitle } from "../src/ui/lib/tabStrings";
import tabsSource from "../src/ui/lib/Tabs.tsx?raw";
import remoteTabsSource from "../src/ui/plugins/RemoteTabs.tsx?raw";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});

const MARK = { icon: "bot", text: "Start the dev server", label: "opened by an agent: Start the dev server" };

describe("tabMarkOf", () => {
  it("keeps the icon, the text and the label", () => {
    expect(tabMarkOf(MARK)).toEqual(MARK);
  });

  it("trims the label and the text, and drops an empty icon or text", () => {
    expect(tabMarkOf({ label: "  by an agent ", text: "  ", icon: "" })).toEqual({ label: "by an agent", icon: undefined, text: undefined });
  });

  it("is none without a non-blank label, or for a value that is not an object", () => {
    for (const bad of [undefined, null, "bot", 3, true, [], ["x"], {}, { label: "" }, { label: "  " }, { label: 4, text: "x" }, { icon: "bot", text: "x" }]) {
      expect(tabMarkOf(bad)).toBeUndefined();
    }
  });

  it("keeps markup in the text as text: nothing is parsed", () => {
    expect(tabMarkOf({ label: "x", text: "<img src=x onerror=alert(1)>" })?.text).toBe("<img src=x onerror=alert(1)>");
  });

  it("ignores icon and text of another type", () => {
    expect(tabMarkOf({ label: "x", icon: 3, text: { a: 1 } })).toEqual({ label: "x", icon: undefined, text: undefined });
  });
});

describe("a marked tab's name and tooltip", () => {
  it("adds the mark's label after the tab's name", () => {
    expect(tabText("marked", { mark: MARK.label })).toBe(", opened by an agent: Start the dev server");
  });

  it("puts the mark's label in the tooltip, after the label and not saved", () => {
    expect(tabTitle({ label: "Windows PowerShell", mark: MARK })).toBe("Windows PowerShell, opened by an agent: Start the dev server");
    expect(tabTitle({ label: "a.ts", dot: true, mark: MARK })).toBe("a.ts · not saved, opened by an agent: Start the dev server");
    expect(tabTitle({ label: "a.ts", dot: true })).toBe("a.ts · not saved");
    expect(tabTitle({ label: "a.ts" })).toBe("a.ts");
  });

  it("does not fill placeholders a label holds", () => {
    expect(tabTitle({ label: "{mark}", mark: { label: "{title}" } })).toBe("{mark}, {title}");
  });
});

describe("the tree", () => {
  it("takes a tab's mark", () => {
    const tree = new ViewTree();
    const tab = el("t1", "ui-tab", { key: "a", label: "Windows PowerShell", icon: "terminal", mark: MARK });
    const strip = el("tabs", "ui-tabs", { label: "Sessions" }, [tab], ["select"]);
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: strip }])).toEqual([]);
    const drawn = tree.nodes.t1;
    expect(drawn?.kind === "element" ? drawn.props.mark : undefined).toEqual(MARK);
  });
});

describe("the strip", () => {
  it("reads the mark through tabMarkOf", () => {
    expect(remoteTabsSource).toContain("get mark() { return tabMarkOf(tab.props.mark); }");
  });

  it("draws the pill after the label, hidden from readers, and the label as screen-reader text", () => {
    const label = tabsSource.indexOf("<span class={cx(TAB_LABEL_FIT");
    const pill = tabsSource.indexOf("<span class={cx(TAB_MARK, mark().text === undefined ? TAB_MARK_PAD_ICON : TAB_MARK_PAD_TEXT)} aria-hidden=\"true\">");
    expect(label).toBeGreaterThan(0);
    expect(pill).toBeGreaterThan(label);
    expect(tabsSource).toContain('<span class="sr-only">{tabText("marked", { mark: mark().label })}</span>');
    expect(tabsSource).toContain("title={tabTitle(tab)}");
  });

  it("draws the text as a text node, cut with an ellipsis at 10rem", () => {
    expect(tabsSource).toContain("<span class={TAB_MARK_TEXT}>{text()}</span>");
    expect(tabsSource).toMatch(/TAB_MARK_TEXT = "ui-tab-mark-text min-inline-0 max-inline-\[10rem\] overflow-hidden text-ellipsis"/);
    expect(tabsSource).not.toContain("innerHTML");
  });

  it("takes its colours and radius from the theme's tokens", () => {
    expect(tabsSource).toMatch(/ui-tab-mark [^"]*rounded-pill bg-accent-soft/);
    expect(tabsSource).toContain("text-accent-text");
  });
});
