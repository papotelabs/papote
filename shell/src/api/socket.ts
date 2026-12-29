// The browser's WebSocket behind the connection's small socket interface (api/connection.ts).

import { nativeAddEventListener, nativeClose, nativeCloseOf, nativeMessageData, nativeSend, openNativeSocket } from "./guard";

/** What the connection needs of a WebSocket; the browser's fits, tests pass a fake. */
export interface SocketLike {
  send(data: string): void;
  close(code?: number, reason?: string): void;
  onopen: ((event: unknown) => void) | null;
  onmessage: ((event: { data: unknown }) => void) | null;
  onclose: ((event: { code: number; reason: string }) => void) | null;
  onerror: ((event: unknown) => void) | null;
}

/**
 * The browser's WebSocket behind the connection's small socket interface: opened with the
 * constructor guard.ts took at boot, sent to and closed with its `send` and `close`, listened to
 * with its `addEventListener` (never the `onmessage` setters page code may replace), and its
 * messages read with the `data` getter taken at boot, so page code of a power plugin that replaces
 * any of them later never sees the token, the requests or the answers, nor rewrites them.
 */
export function openWebSocket(url: string, protocols: string[]): SocketLike {
  const ws = openNativeSocket(url, protocols);
  const socket: SocketLike = {
    send: (data) => { nativeSend(ws, data); },
    close: (code, reason) => { nativeClose(ws, code, reason); },
    onopen: null,
    onmessage: null,
    onclose: null,
    onerror: null,
  };
  nativeAddEventListener(ws, "open", (event) => socket.onopen?.(event));
  nativeAddEventListener(ws, "message", (event) => socket.onmessage?.({ data: nativeMessageData(event) }));
  nativeAddEventListener(ws, "close", (event) => socket.onclose?.(nativeCloseOf(event)));
  nativeAddEventListener(ws, "error", (event) => socket.onerror?.(event));
  return socket;
}
