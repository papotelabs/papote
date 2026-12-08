// How long an install plan has left, counted from when its answer arrived: `expiresInMs` is
// relative, so neither the server's clock nor the browser's is read against the other
// (`expiresAt` is the server's time and is not used here).

/** Milliseconds left of a plan received at `arrivedAt` (browser time), as of `now`; 0 or less: expired. */
export function expiryLeftMs(expiresInMs: number, arrivedAt: number, now: number): number {
  return expiresInMs - (now - arrivedAt);
}
