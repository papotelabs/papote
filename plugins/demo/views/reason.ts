// The one way the views turn a caught value into the reason they show.

/** The message of a caught error, or the value as text when it is not an `Error`. */
export function reason(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
