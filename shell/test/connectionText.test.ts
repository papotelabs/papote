// The words the banner and the status bar give each connection status.

import { describe, expect, it } from "vitest";
import type { ConnectionStatus } from "../src/api/connection";
import { connectionBanner, connectionLabel } from "../src/ui/frame/connectionText";

describe("connectionText", () => {
  it("shows no banner while ready, and one for every other status", () => {
    const ready: ConnectionStatus = { kind: "ready", server: { api: 1, server: "0.1.0", host: null } };
    expect(connectionBanner(ready)).toBeNull();
    expect(connectionLabel(ready)).toBe("Connected · papote-server 0.1.0");
    const others: ConnectionStatus[] = [
      { kind: "connecting" },
      { kind: "reconnecting", attempt: 2, reason: "The connection was lost." },
      { kind: "failed", reason: "No sidecar." },
      { kind: "stopped" },
    ];
    for (const status of others) {
      expect(connectionBanner(status)?.kind).toBe(status.kind);
      expect(connectionLabel(status)).not.toMatch(/^Connected/);
    }
  });

  it("words the stopped status as disconnected, not as a failure", () => {
    expect(connectionBanner({ kind: "stopped" })).toMatchObject({ role: "status", bad: false });
    expect(connectionLabel({ kind: "stopped" })).toBe("Disconnected");
  });
});
