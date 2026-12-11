// How a Markdown file is shown, and an SVG: `text` is its Text or Code, `rendered` its Rendered or
// Preview (markdown.ts, address.ts, filePane.ts).

/** How a Markdown or SVG file is shown. */
export type Mode = "text" | "rendered";

export const isMode = (v: unknown): v is Mode => v === "text" || v === "rendered";
