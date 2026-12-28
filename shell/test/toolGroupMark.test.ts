// @vitest-environment jsdom
// A tool group's mark (ui/dock/ToolGroup.tsx): ✓ when every call succeeded, ⚠ in the warning colour
// when only some failed, ✕ in the failure colour when all did; the failed count takes the mark's colour.

import type { Message } from "@bindings/Message";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import type { ToolResult } from "../src/state/command";
import { DeclinedContext } from "../src/ui/dock/declinedContext";
import { ToolGroup, type ToolsView } from "../src/ui/dock/ToolGroup";
import type { TurnView } from "../src/ui/dock/TurnLines";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const turn = { agent: () => "Claude", isHead: () => false, live: () => ({ kind: "idle" }), done: () => undefined } as unknown as TurnView;

/** A group of one reply's calls, each failed or not, as `ToolGroup` draws it. */
function group(failures: boolean[], declined: string[] = []): HTMLElement {
  const message = { blocks: failures.map((_, i) => ({ type: "toolCall", id: `call_${i}`, name: "files.read", input: {} })) } as unknown as Message;
  const tools: ToolsView = {
    parts: () => undefined,
    members: () => failures.map((_, i) => ({ message: "m_1", block: i })),
    hidden: () => false,
  };
  const resultOf = (id: string): ToolResult => ({ type: "toolResult", toolCallId: id, content: "", isError: failures[Number(id.slice(5))] === true });
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(DeclinedContext.Provider, {
    value: (call: string) => declined.includes(call),
    get children() {
      return createComponent(ToolGroup, { group: "g:m_1:0", tools, messageOf: () => message, conversation: "c_1", resultOf, turn });
    },
  }), host);
  return host;
}

const mark = (host: HTMLElement) => host.querySelector<HTMLElement>("[data-group-state]");
const failedCount = (host: HTMLElement) => host.querySelector<HTMLElement>('[data-part="tool-group-failed"]');

describe("a tool group's mark", () => {
  it("is ✓ with no failed count when every call succeeded", () => {
    const host = group([false, false]);
    expect(mark(host)?.dataset.groupState).toBe("done");
    expect(mark(host)?.textContent).toBe("✓");
    expect(failedCount(host)).toBeNull();
  });

  it("is a warning ⚠ when some calls failed and others did not", () => {
    const host = group([false, true, false]);
    expect(mark(host)?.dataset.groupState).toBe("partial");
    expect(mark(host)?.textContent).toBe("⚠");
    expect(mark(host)?.className).toContain("text-pending-text");
    expect(failedCount(host)?.textContent).toBe("· 1 failed");
    expect(failedCount(host)?.className).toContain("text-pending-text");
    expect(host.querySelector(".sr-only")?.textContent).toBe("Some failed");
  });

  it("keeps its mark and counts on one line, and lets only the list of tools be cut", () => {
    const host = group([false, true, false]);
    const summary = host.querySelector("summary");
    const fixed = [mark(host), host.querySelector('[data-part="tool-group-count"]'), failedCount(host)];
    for (const el of fixed) {
      expect(el?.classList.contains("shrink-0")).toBe(true);
      expect(el?.classList.contains("whitespace-nowrap")).toBe(true);
    }
    expect(summary?.firstElementChild?.classList.contains("shrink-0")).toBe(true);
    const tools = host.querySelector('[data-part="tool-group-tools"]');
    expect(tools?.classList.contains("truncate")).toBe(true);
    expect(tools?.classList.contains("min-inline-0")).toBe(true);
    expect(tools?.classList.contains("shrink-0")).toBe(false);
    expect(summary?.classList.contains("flex")).toBe(true);
    expect(summary?.classList.contains("flex-wrap")).toBe(false);
    expect(summary?.getAttribute("title")).toBe("Files · read ×3");
  });

  it("counts a declined call apart, never as failed, and is – when every call was declined", () => {
    const host = group([false, true, false], ["call_0"]);
    expect(failedCount(host)?.textContent).toBe("· 1 failed");
    const declined = host.querySelector<HTMLElement>('[data-part="tool-group-declined"]');
    expect(declined?.textContent).toBe("· 1 declined");
    expect(declined?.className).toContain("text-muted");
    dispose?.();
    document.body.innerHTML = "";
    const all = group([true, true], ["call_0", "call_1"]);
    expect(mark(all)?.dataset.groupState).toBe("declined");
    expect(mark(all)?.textContent).toBe("–");
    expect(failedCount(all)).toBeNull();
  });

  it("is a failure ✕ when every call failed", () => {
    const host = group([true, true]);
    expect(mark(host)?.dataset.groupState).toBe("failed");
    expect(mark(host)?.textContent).toBe("✕");
    expect(failedCount(host)?.className).toContain("text-bad-text");
  });
});
