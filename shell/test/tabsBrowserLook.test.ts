// The browser look of `ui-tabs` (ui/lib/Tabs.tsx, bridged by plugins/RemoteTabs.tsx): rounded tabs on
// a darker strip, the current one joined to the surface below, a "+" after the last tab that sends
// `add`. Source checks, as the other strip tests: the pieces must stay wired.

import { describe, expect, it } from "vitest";
import { GROW } from "../src/ui/lib/FieldNote";
import tabsSource from "../src/ui/lib/Tabs.tsx?raw";
import iconSource from "../src/ui/lib/Icon.tsx?raw";
import textFieldSource from "../src/ui/plugins/RemoteTextField.tsx?raw";
import remoteTabsSource from "../src/ui/plugins/RemoteTabs.tsx?raw";
import { COMPONENTS } from "../../packages/plugin/src/componentSpecs";

describe("ui-tabs look: browser", () => {
  it("is a prop of the spec, with the add button's name and event", () => {
    expect(COMPONENTS["ui-tabs"].props).toEqual(expect.arrayContaining(["look", "addLabel"]));
    expect(COMPONENTS["ui-tabs"].events).toContain("add");
  });

  it("draws a flexible-width, rounded tab joined to the surface, and a + after the last", () => {
    expect(tabsSource).toContain("STRIP_BROWSER");
    expect(tabsSource).toContain("data-current:bg-surface");
    expect(tabsSource).toContain("inline-[15rem] min-inline-[7.5rem] flex-[0_1_auto]");
    expect(tabsSource).toContain('own.look === "browser"');
    expect(tabsSource).toContain('data-action="add-tab"');
  });

  it("left-aligns the title after the icon", () => {
    expect(tabsSource).toContain('"min-inline-0 flex-1 justify-start text-start ');
    expect(tabsSource).toContain('"flex-[1_1_auto] text-start"');
  });

  it("lets a ui-text-field grow, and draws the icons the browser view uses", () => {
    expect(COMPONENTS["ui-text-field"].props).toContain("grow");
    expect(textFieldSource).toContain("? GROW : undefined");
    expect(GROW).toContain("flex-1 min-inline-0");
    for (const name of ["ellipsis-vertical", "loader-circle", "shield-alert"]) expect(iconSource).toContain(`"${name}"`);
  });

  it("is passed from the view's props, the + only when the view listens to add", () => {
    expect(remoteTabsSource).toContain('props.node.props.look === "browser"');
    expect(remoteTabsSource).toContain('listens(props.node.id, "add")');
    expect(remoteTabsSource).toContain('send("add", null)');
  });
});
