// What a fenced block drawn as a picture comes to (ui/lib/diagrams/MarkdownDiagram.tsx): a drawing
// that never throws, so a block that cannot be drawn says why, above its source. Which languages
// are drawn is the workspace's plugins' (`shell.fence`). Pure.

/** A drawing, or why there is none: `F` is how the failure is told, a short message unless the caller words it. */
export type Drawn<T, F extends object = { message: string }> = { ok: true; value: T } | ({ ok: false } & F);

/** Longest reason shown under a block that was not drawn. */
const MAX_REASON = 300;

/** Why drawing failed, in one short line: the error's message, else a plain sentence. */
export function drawingError(error: unknown): string {
  let raw = "";
  if (error instanceof Error) raw = error.message;
  else if (typeof error === "string") raw = error;
  const line = raw.replace(/\s+/g, " ").trim();
  if (line === "") return "the drawing failed.";
  return line.length > MAX_REASON ? `${line.slice(0, MAX_REASON - 1)}…` : line;
}

/** `draw()`'s result, or its failure (loading the drawer and drawing both may throw) as `failed` words it; without it, the error's message. */
export function drawSafely<T>(draw: () => Promise<T>): Promise<Drawn<T>>;
export function drawSafely<T, F extends object>(draw: () => Promise<T>, failed: (error: unknown) => F): Promise<Drawn<T, F>>;
export async function drawSafely<T>(
  draw: () => Promise<T>,
  failed: (error: unknown) => object = (error) => ({ message: drawingError(error) }),
): Promise<Drawn<T, object>> {
  try {
    return { ok: true, value: await draw() };
  } catch (error: unknown) {
    return { ok: false, ...failed(error) };
  }
}
