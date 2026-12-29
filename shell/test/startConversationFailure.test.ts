// @vitest-environment jsdom
// A first message that fails to go (state/client.ts `startConversation`): the conversation exists,
// its text waits in its composer, and the error's reason is said in a toast.

import { describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  // Until a test says otherwise every request waits: the client's own subscriptions at import included.
  request: vi.fn<(method: string, params: unknown) => Promise<unknown>>(() => new Promise(() => undefined)),
  toasts: [] as unknown[][],
}));

vi.mock("../src/api/connection", () => ({
  // A stand-in whose every method but `request` does nothing (a subscription's `on` gives back an off).
  // eslint-disable-next-line @typescript-eslint/no-extraneous-class
  Connection: class {
    constructor() {
      // eslint-disable-next-line @typescript-eslint/no-unsafe-class-instance-assignment
      return new Proxy({ request: fake.request }, {
        get: (target, key) => (key in target ? (target as Record<PropertyKey, unknown>)[key] : () => () => undefined),
      });
    }
  },
}));
vi.mock("../src/state/toasts", () => ({ toasts: { pushView: (...args: unknown[]) => { fake.toasts.push(args); } } }));

const { startConversation } = await import("../src/state/client");
const { draftOf } = await import("../src/state/drafts");

describe("startConversation", () => {
  it("says why the first message failed and keeps its text in the composer", async () => {
    fake.request.mockImplementation((method) => {
      if (method === "sub") return new Promise(() => undefined);
      if (method === "conversation.create") return Promise.resolve({ conversation: { id: "c1" } });
      return Promise.reject(new Error("No provider is set up"));
    });
    expect(await startConversation(null, "hello there")).toBe("c1");
    expect(draftOf("c1")).toBe("hello there");
    const view = fake.toasts[0]?.[3] as { text: string; tone: string };
    expect(view.tone).toBe("danger");
    expect(view.text).toContain("No provider is set up");
  });
});
