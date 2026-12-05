// Test doubles: a transport for Topics and a socket for Connection.

import type { PatchNotice } from "@bindings/PatchNotice";
import type { SocketLike } from "../src/api/connection";
import { RpcFailure, codes, type Method, type Methods } from "../src/api/rpc";
import type { TopicTransport } from "../src/api/topics";
import type { WorkerLike } from "../src/plugins/runtime";

interface Call {
  method: string;
  params: unknown;
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
}

export class FakeTransport implements TopicTransport {
  ready = true;
  calls: Call[] = [];
  private patch: ((notice: PatchNotice) => void) | null = null;
  private readyHandler: (() => void) | null = null;

  isReady(): boolean {
    return this.ready;
  }

  request<M extends Method>(method: M, params: Methods[M]["params"]): Promise<Methods[M]["result"]> {
    return new Promise((resolve, reject) => {
      this.calls.push({ method, params, resolve: resolve, reject });
    });
  }

  onPatch(handler: (notice: PatchNotice) => void): () => void {
    this.patch = handler;
    return () => undefined;
  }

  onReady(handler: () => void): () => void {
    this.readyHandler = handler;
    return () => undefined;
  }

  /** The calls of one method, in order. */
  of(method: string): Call[] {
    return this.calls.filter((c) => c.method === method);
  }

  push(notice: PatchNotice): void {
    this.patch?.(notice);
  }

  becomeReady(): void {
    this.ready = true;
    this.readyHandler?.();
  }

  failLast(method: string, code: number, message: string): void {
    this.of(method).at(-1)?.reject(new RpcFailure({ code, message }));
  }

  dropAll(): void {
    for (const c of this.calls) c.reject(new RpcFailure({ code: codes.disconnected, message: "lost" }));
  }
}

export class FakeSocket implements SocketLike {
  sent: unknown[] = [];
  closed = false;
  onopen: ((event: unknown) => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: ((event: { code: number; reason: string }) => void) | null = null;
  onerror: ((event: unknown) => void) | null = null;

  constructor(
    readonly url: string,
    readonly protocols: string[],
  ) {}

  send(data: string): void {
    this.sent.push(JSON.parse(data));
  }

  close(): void {
    this.closed = true;
  }

  /** The server side: open, answer, notify, drop. */
  open(): void {
    this.onopen?.({});
  }

  reply(id: number, result: unknown): void {
    this.onmessage?.({ data: JSON.stringify({ jsonrpc: "2.0", id, result }) });
  }

  fail(id: number, code: number, message: string, data?: unknown): void {
    this.onmessage?.({ data: JSON.stringify({ jsonrpc: "2.0", id, error: { code, message, data } }) });
  }

  notify(params: unknown, method = "patch"): void {
    this.onmessage?.({ data: JSON.stringify({ jsonrpc: "2.0", method, params }) });
  }

  /** A frame exactly as given: text that may not be JSON, or binary data. */
  frame(data: unknown): void {
    this.onmessage?.({ data });
  }

  drop(): void {
    this.onclose?.({ code: 1006, reason: "" });
  }

  lastRequest(): { id: number; method: string; params: unknown } {
    const last = this.sent.at(-1) as { id: number; method: string; params: unknown } | undefined;
    if (!last) throw new Error("nothing sent");
    return last;
  }
}

/** Lets pending promise callbacks run. */
export async function settle(): Promise<void> {
  for (let i = 0; i < 5; i++) await Promise.resolve();
}

/** A view's worker: what the shell posted, and the worker's side (`emit`, `crash`). */
export class FakeWorker implements WorkerLike {
  posted: unknown[] = [];
  terminated = false;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onerror: ((event: { message?: string }) => void) | null = null;
  postMessage(message: unknown): void { this.posted.push(message); }
  terminate(): void { this.terminated = true; }
  /** The worker posts to the shell. */
  emit(data: unknown): void { this.onmessage?.({ data }); }
  kinds(): unknown[] { return this.posted.map((m) => (m as { t: string }).t); }
}
