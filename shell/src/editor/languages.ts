// The editor's languages for stage E1 (wiki: Code editor widget, "Build order"): Rust,
// TypeScript (and JavaScript), JSON, Markdown, TOML and plain text. Each pack is loaded on
// demand, so a page without an editor downloads none of them.

import type { Extension } from "@codemirror/state";

export type LanguageId = "rust" | "typescript" | "javascript" | "json" | "markdown" | "toml" | "text";

const BY_EXTENSION: Record<string, LanguageId> = {
  rs: "rust",
  ts: "typescript",
  tsx: "typescript",
  mts: "typescript",
  cts: "typescript",
  js: "javascript",
  jsx: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  json: "json",
  jsonc: "json",
  md: "markdown",
  markdown: "markdown",
  toml: "toml",
};

const KNOWN: readonly string[] = ["rust", "typescript", "javascript", "json", "markdown", "toml", "text"] satisfies LanguageId[];

/** The language of a document: the `language` prop when known, else the path's extension, else text. */
export function languageOf(language: unknown, path: string): LanguageId {
  if (typeof language === "string" && KNOWN.includes(language)) return language as LanguageId;
  if (typeof language === "string" && language !== "") return "text";
  const name = path.split("/").pop() ?? "";
  if (name === "Cargo.lock") return "toml";
  const dot = name.lastIndexOf(".");
  return dot > 0 ? (BY_EXTENSION[name.slice(dot + 1).toLowerCase()] ?? "text") : "text";
}

/** The language pack, loaded on first use; JSX only in a `.tsx` or `.jsx` file (it misreads `<T>` casts). */
export async function loadLanguage(id: LanguageId, path: string): Promise<Extension> {
  const jsx = /\.[jt]sx$/i.test(path);
  switch (id) {
    case "rust":
      return (await import("@codemirror/lang-rust")).rust();
    case "typescript":
      return (await import("@codemirror/lang-javascript")).javascript({ typescript: true, jsx });
    case "javascript":
      return (await import("@codemirror/lang-javascript")).javascript({ jsx });
    case "json":
      return (await import("@codemirror/lang-json")).json();
    case "markdown":
      return (await import("@codemirror/lang-markdown")).markdown();
    case "toml": {
      const [{ StreamLanguage }, { toml }] = await Promise.all([import("@codemirror/language"), import("@codemirror/legacy-modes/mode/toml")]);
      return StreamLanguage.define(toml);
    }
    case "text":
      return [];
  }
}
