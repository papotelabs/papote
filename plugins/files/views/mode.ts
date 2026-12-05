// How a Markdown file is shown (markdown.ts, address.ts, filePane.ts).

/** How a Markdown file is shown. */
export type Mode = "text" | "rendered";

export const isMode = (v: unknown): v is Mode => v === "text" || v === "rendered";
