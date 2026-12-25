// The browser's WebSocket behind the connection's small socket interface (api/connection.ts).

import { nativeClose, nativeSend, openNativeSocket } from "./guard";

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
 * constructor guard.ts took at boot, and sent to and closed with its `send` and `close`, so page
 * code of a power plugin that replaces them later never sees the token or the requests.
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
  ws.onopen = (event) => socket.onopen?.(event);
  ws.onmessage = (event: MessageEvent<unknown>) => socket.onmessage?.({ data: event.data });
  ws.onclose = (event) => socket.onclose?.({ code: event.code, reason: event.reason });
  ws.onerror = (event) => socket.onerror?.(event);
  return socket;
}
