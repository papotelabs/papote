// What a fenced block drawn as a picture comes to (ui/lib/diagrams/MarkdownDiagram.tsx): a drawing
// that never throws, so a block that cannot be drawn keeps its source as text with the reason
// under it. Which languages are drawn is the workspace's plugins' (`shell.fence`). Pure.

/** A drawing, or why there is none. */
export type Drawn<T> = { ok: true; value: T } | { ok: false; message: string };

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

/** `draw()`'s result, or its failure as a reason: loading the drawer and drawing both may throw. */
export async function drawSafely<T>(draw: () => Promise<T>): Promise<Drawn<T>> {
  try {
    return { ok: true, value: await draw() };
  } catch (error: unknown) {
    return { ok: false, message: drawingError(error) };
  }
}
