// `/c/<id>`: the conversation's workspace from its topic, the topic released once answered, on
// an error, or when the caller gives up (while the backend is down, it would wait for good).

import { describe, expect, it } from "vitest";
import { codes } from "../src/api/rpc";
import { Topics } from "../src/api/topics";
import { TopicFailure, findWorkspaceOf } from "../src/state/workspaceOf";
import { FakeTransport, settle } from "./fakes";

const T = "conversation/c_1";
const snapshot = (workspace: string | null) => ({ conversation: { id: "c_1", workspace }, messages: {} });

function setup(ready = true) {
  const transport = new FakeTransport();
  transport.ready = ready;
  const topics = new Topics(transport, (fn) => { fn(); });
  return { transport, topics };
}

describe("findWorkspaceOf", () => {
  it("answers the workspace, or null outside any, and releases the topic", async () => {
    for (const workspace of ["dev", null]) {
      const { transport, topics } = setup();
      const found = findWorkspaceOf(topics, "c_1");
      transport.of("sub")[0]?.resolve({ topic: T, seq: 1, snapshot: snapshot(workspace) });
      await expect(found).resolves.toBe(workspace);
      expect(transport.of("unsub")).toHaveLength(1);
    }
  });

  it("rejects with the topic's error and releases it", async () => {
    const { transport, topics } = setup();
    const found = findWorkspaceOf(topics, "c_1");
    transport.failLast("sub", codes.notFound, "no such conversation");
    await expect(found).rejects.toThrow("no such conversation");
    // With its code, which tells "no such conversation" from a read that failed.
    await expect(found).rejects.toBeInstanceOf(TopicFailure);
    await expect(found).rejects.toMatchObject({ code: codes.notFound });
    expect(transport.of("unsub")).toHaveLength(1);
  });

  it("gives up the subscription when aborted while the backend is down", async () => {
    const { transport, topics } = setup(false);
    const abandon = new AbortController();
    const found = findWorkspaceOf(topics, "c_1", abandon.signal);
    await settle();
    abandon.abort();
    await expect(found).rejects.toBe(abandon.signal.reason);

    // Released: the next connection does not subscribe to it.
    transport.becomeReady();
    expect(transport.of("sub")).toHaveLength(0);
  });

  it("refuses at once with a signal already aborted, subscribing to nothing", async () => {
    const { transport, topics } = setup();
    const abandon = new AbortController();
    abandon.abort();
    await expect(findWorkspaceOf(topics, "c_1", abandon.signal)).rejects.toBe(abandon.signal.reason);
    expect(transport.of("sub")).toHaveLength(0);
  });
});
