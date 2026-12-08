// @vitest-environment jsdom
// Fixes in the conversation side and a plugin's requests (review S5, 2026-12-07): a request's
// checkbox is named by the words it shows; "Compacted here" keeps its summary reachable; an
// uploading draft image says so to a screen reader.

import type { Compaction } from "@bindings/Compaction";
import type { RequestView } from "@bindings/RequestView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import type { DraftImage } from "../src/state/draftImages";
import { CompactedHere } from "../src/ui/dock/CompactedHere";
import { DraftImageStrip } from "../src/ui/dock/DraftImageStrip";
import { RequestList } from "../src/ui/plugins/RequestList";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(fn: () => Element | Element[] | ReturnType<typeof createComponent>): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(fn, host);
  return host;
}

describe("a plugin's requests", () => {
  it("name each checkbox by its words, described by the item as written (WCAG 2.5.3)", () => {
    const requests: RequestView[] = [{ item: "network:api.github.com", words: "Reach api.github.com", size: "medium", glob: false }];
    const host = mount(() => createComponent(RequestList, { plugin: "git", requests, onToggle: () => undefined }));
    const box = host.querySelector<HTMLInputElement>('input[type="checkbox"]');
    expect(box?.hasAttribute("aria-label")).toBe(false);
    expect(box?.closest("label")?.textContent).toContain("Reach api.github.com");
    const described = box?.getAttribute("aria-describedby") ?? "";
    expect(document.getElementById(described)?.textContent).toBe("network:api.github.com");
  });
});

describe("Compacted here", () => {
  it("keeps the summary's disclosure out of the separator", () => {
    const compaction: Compaction = { upTo: "m_1", by: "papote", summary: "What was said.", model: "demo/default", tokensBefore: 182000, costMicros: 0, at: 0 } as unknown as Compaction;
    const host = mount(() => createComponent(CompactedHere, { compaction }));
    const summary = host.querySelector("summary");
    expect(summary).not.toBeNull();
    expect(summary?.closest('[role="separator"]')).toBeNull();
    expect(host.querySelector("hr")).not.toBeNull();
  });
});

describe("an uploading draft image", () => {
  it("says it is uploading", () => {
    const images: DraftImage[] = [{ key: "img-1", state: "uploading", src: null, mime: null, width: 0, height: 0, attachment: null, error: null }];
    const host = mount(() => createComponent(DraftImageStrip, { images, onRemove: () => undefined }));
    expect(host.querySelector('output[data-uploading]')?.textContent).toBe("Uploading image 1");
  });
});
