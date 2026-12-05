// Small helpers the Files views share.

/** Whether `v` is a plain object (not null, not an array). */
export const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** The message of a caught value: an `Error`'s, else the value as text. */
export const reason = (error: unknown): string => (error instanceof Error ? error.message : String(error));
