// What the shell says about its connection, one case per status. The switches end in `never`, so a
// status added to ConnectionStatus fails the type check here until it is worded.

import type { ConnectionStatus } from "../../api/connection";
import { cnt } from "../../api/connectionStrings";

export interface ConnectionBannerText {
  /** `data-connection` on the banner, for tests and links. */
  kind: Exclude<ConnectionStatus["kind"], "ready">;
  text: string;
  /** An alert interrupts a screen reader; a status waits its turn. */
  role: "status" | "alert";
  bad: boolean;
  /** The setting that mends it, when the banner can open it (a refused access key). */
  fix?: "remote-backend";
  /** The banner carries "Retry now" (a refused key, a blocked address). */
  retry?: true;
}

/**
 * The banner under the top bar, or null while connected. `now` (epoch ms) counts down the wait of a
 * server that blocked this address.
 */
export function connectionBanner(status: ConnectionStatus, now: number = Date.now()): ConnectionBannerText | null {
  switch (status.kind) {
    case "ready":
      return null;
    case "connecting":
      return { kind: "connecting", text: "Connecting to Papote's backend…", role: "status", bad: false };
    case "reconnecting":
      // A server that refused the access key says so itself, and offers the key's setting.
      if (status.fix !== undefined) return { kind: "reconnecting", text: status.reason, role: "alert", bad: true, fix: status.fix, retry: true };
      if (status.until !== undefined) {
        const seconds = Math.max(0, Math.ceil((status.until - now) / 1000));
        return { kind: "reconnecting", text: cnt("wait.tooMany", { seconds: String(seconds) }), role: "status", bad: false, retry: true };
      }
      return {
        kind: "reconnecting",
        text: `${status.reason} Reconnecting (attempt ${status.attempt})… What you see may be out of date.`,
        role: "status",
        bad: false,
      };
    case "failed":
      return { kind: "failed", text: `Papote's backend cannot be reached. ${status.reason}`, role: "alert", bad: true };
    case "stopped":
      return {
        kind: "stopped",
        text: "Disconnected from Papote's backend. What you see may be out of date.",
        role: "status",
        bad: false,
      };
    default:
      return unreachable(status);
  }
}

/** The status bar's connection item. */
export function connectionLabel(status: ConnectionStatus): string {
  switch (status.kind) {
    case "ready":
      return `Connected · papote-server ${status.server.server}`;
    case "connecting":
      return "Connecting";
    case "reconnecting":
      return "Reconnecting";
    case "failed":
      return "Not connected";
    case "stopped":
      return "Disconnected";
    default:
      return unreachable(status);
  }
}

function unreachable(status: never): never {
  throw new Error(`Unknown connection status: ${JSON.stringify(status)}`);
}
