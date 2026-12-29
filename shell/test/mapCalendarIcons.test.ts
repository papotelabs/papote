// @vitest-environment jsdom
// The Map and Calendar plugins' icons (ui/lib/pluginViewIcons.tsx, `map-pin` in linkIcons.tsx;
// plugins/map, plugins/calendar: the plugins, their tabs, a place's pin): each is drawn with its
// own lines, not the placeholder.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { LucideIcon, iconFor } from "../src/ui/lib/Icon";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

describe("the Map and Calendar plugins' icons", () => {
  it.each([["map", 3], ["map-pin", 2], ["calendar", 4]] as const)("%s is drawn, not the placeholder", (name, parts) => {
    expect(iconFor(name)).not.toBe(iconFor("no-such-icon"));
    const box = document.createElement("div");
    document.body.append(box);
    dispose = render(() => createComponent(LucideIcon, { name }), box);
    const svg = box.querySelector(`svg[data-icon="${name}"]`);
    expect(svg?.getAttribute("aria-hidden")).toBe("true");
    expect(svg?.children).toHaveLength(parts);
  });
});
