// `push.front` as a lease (crates/papote-server/src/push/devices.rs): true when Papote comes in
// front, again every `FRONT_RENEW_MS` while it stays (the server lets it lapse after 75 s, so a
// frozen phone is pushed to again), false when it leaves. The server holds it per connection: a
// background tab's `false` ends its own lease, never the front tab's.

/** How often the lease is renewed while in front. */
export const FRONT_RENEW_MS = 30_000;

export interface FrontDeps {
  send: (front: boolean) => void;
  /** Calls `fn` every `ms`; answers what stops it. */
  every: (fn: () => void, ms: number) => () => void;
}

export function createPushFront(deps: FrontDeps) {
  let front = false;
  let stop: (() => void) | null = null;

  /** In front or not; sent only when it changes. */
  const set = (next: boolean): void => {
    if (next === front) return;
    front = next;
    stop?.();
    stop = null;
    deps.send(next);
    if (next) stop = deps.every(() => { deps.send(true); }, FRONT_RENEW_MS);
  };

  /** Sends it again while in front: a new connection holds no lease of the old one. */
  const renew = (): void => {
    if (front) deps.send(true);
  };

  return { set, renew };
}
