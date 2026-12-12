// Generic guards for JSON that comes off the wire, used by every wire reader.

/** A JSON object (not an array, not null). */
export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * Every member of a string union, from a record that names each one: a member missing from the
 * record (a new server reason) is a compile error, as is one the union lacks.
 */
export function membersOf<T extends string>(all: Record<T, true>): readonly T[] {
  return Object.keys(all) as T[];
}
