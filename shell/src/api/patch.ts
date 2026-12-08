// Applying `set` / `append` ops to a topic's snapshot, as papote-core's `view::apply` does.
//
// The functions mutate the value they are given. The store hands them a `produce` draft, so
// each op touches only the signals on its path: an `append` to a message's text notifies that
// text and nothing else (frontend performance principles 5 and 6).

import type { PatchOp } from "@bindings/PatchOp";
import type { PatchNotice } from "@bindings/PatchNotice";
import type { PathSeg } from "@bindings/PathSeg";
import { isRecord } from "./json";

/** An op that does not fit the snapshot: the caller treats it as a lost patch and resubscribes. */
export class PatchError extends Error {
  override name = "PatchError";
}

// The guard lives in json.ts; kept exported here for the readers outside api/ that import it from this module.
export { isRecord };

/** A `patch` notification's params, when they read as one. */
export function isPatchNotice(value: unknown): value is PatchNotice {
  return isRecord(value) && typeof value.topic === "string" && typeof value.seq === "number" && Array.isArray(value.ops);
}

function describe(path: readonly PathSeg[]): string {
  return path.map(String).join("/");
}

/**
 * `__proto__` reaches an object's prototype (Object.prototype itself, through a store draft):
 * a path through it would change every object of the page, so no op may name it.
 */
const FORBIDDEN = "__proto__";

/** A property of the object itself, never one it inherits (`constructor`, `toString`…). */
function own(node: Record<string, unknown>, key: string): unknown {
  return Object.hasOwn(node, key) ? node[key] : undefined;
}

/** Refuses a path naming `__proto__` or an index that is not a whole number, before any change. */
function checkPath(path: readonly PathSeg[]): void {
  for (const seg of path) {
    if (typeof seg === "string" ? seg === FORBIDDEN : !Number.isInteger(seg)) {
      throw new PatchError(`a forbidden segment in ${describe(path)}`);
    }
  }
}

/** Walks to the parent of the path's last segment, creating missing objects on the way. */
function parentOf(root: unknown, path: readonly PathSeg[]): unknown {
  let node = root;
  for (let i = 0; i < path.length - 1; i++) {
    const seg = path[i];
    if (typeof seg === "string" && isRecord(node)) {
      let next = own(node, seg);
      if (next === undefined) {
        next = {};
        node[seg] = next;
      }
      node = next;
    } else if (typeof seg === "number" && Array.isArray(node)) {
      if (seg < 0 || seg >= node.length) throw new PatchError(`no index at ${describe(path)}`);
      node = node[seg] as unknown;
    } else {
      throw new PatchError(`path does not fit at ${describe(path)}`);
    }
  }
  return node;
}

/** `set`: writes `value` at `last` of `parent`; one past an array's end appends. */
function applySet(parent: unknown, last: PathSeg, value: unknown, path: readonly PathSeg[]): void {
  if (typeof last === "string" && isRecord(parent)) {
    parent[last] = value;
  } else if (typeof last === "number" && Array.isArray(parent)) {
    if (last < 0 || last > parent.length) throw new PatchError(`gap at ${describe(path)}`);
    if (last === parent.length) parent.push(value);
    else parent[last] = value;
  } else {
    throw new PatchError(`cannot set at ${describe(path)}`);
  }
}

/** `append`: adds `text` to the text at `last` of `parent`; anything but text there is refused. */
function applyAppend(parent: unknown, last: PathSeg, text: string, path: readonly PathSeg[]): void {
  let current: unknown;
  if (typeof last === "string" && isRecord(parent)) current = own(parent, last);
  else if (typeof last === "number" && Array.isArray(parent)) current = parent[last];
  if (typeof current !== "string") throw new PatchError(`append needs text at ${describe(path)}`);
  (parent as Record<PathSeg, unknown>)[last] = current + text;
}

/** Applies one op to `root` in place. Throws `PatchError` when the path does not fit. */
export function applyOp(root: unknown, op: PatchOp): void {
  const last = op.path.at(-1);
  if (last === undefined) throw new PatchError("an empty path");
  checkPath(op.path);
  const parent = parentOf(root, op.path);
  if (op.op === "set") applySet(parent, last, op.value, op.path);
  else applyAppend(parent, last, op.text, op.path);
}

/** Applies ops in order; the first that does not fit throws and the rest are not applied. */
export function applyOps(root: unknown, ops: readonly PatchOp[]): void {
  for (const op of ops) applyOp(root, op);
}

function shallowCopy(value: unknown): unknown {
  if (Array.isArray(value)) return value.slice();
  if (isRecord(value)) return { ...value };
  return value;
}

/** The child of `node` at `seg`, when `node` is the kind of container `seg` indexes. */
function childAt(node: unknown, seg: PathSeg): { ok: true; child: unknown } | { ok: false } {
  if (typeof seg === "string" && isRecord(node)) return { ok: true, child: own(node, seg) };
  if (typeof seg === "number" && Array.isArray(node)) return { ok: true, child: node[seg] as unknown };
  return { ok: false };
}

/**
 * Copies each container on the way to the op's parent that is not a copy yet (the snapshot's
 * own, an object an earlier op created, or a value an earlier `set` brought in), so the op can
 * be tried on the copies.
 */
function copyAlong(shadow: unknown, path: readonly PathSeg[], copies: Set<unknown>): void {
  let node = shadow;
  for (const seg of path.slice(0, -1)) {
    const found = childAt(node, seg);
    if (!found.ok) break;
    let child = found.child;
    if ((isRecord(child) || Array.isArray(child)) && !copies.has(child)) {
      const copy = shallowCopy(child);
      copies.add(copy);
      if (Array.isArray(node)) node[seg as number] = copy;
      else if (isRecord(node)) node[seg as string] = copy;
      child = copy;
    }
    node = child;
  }
}

/**
 * Throws `PatchError` when `ops` would not all fit `root`, and changes nothing either way. The
 * ops are tried on a copy of only the objects and arrays on their paths, so the caller can apply
 * them for real knowing none fails half-way (an op that fails leaves the ones before it applied).
 */
export function checkOps(root: unknown, ops: readonly PatchOp[]): void {
  const copies = new Set<unknown>();
  const shadow = shallowCopy(root);
  copies.add(shadow);
  for (const op of ops) {
    checkPath(op.path);
    copyAlong(shadow, op.path, copies);
    applyOp(shadow, op);
  }
}
