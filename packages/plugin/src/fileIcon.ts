// The icon of a file from its path, on one table shared by the shell's `ui-file-icon`, the plugins'
// own lists (`ui-list-item`'s `icon`) and, by test, the Files backend's `icon_of`. The names are
// Lucide's, among those the shell draws.

const BY_ICON: Readonly<Record<string, readonly string[]>> = {
  "file-code": ["rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts", "py", "go", "c", "h", "cpp", "java", "kt", "swift", "rb", "sh", "ps1", "css", "html", "vue", "svelte"],
  "file-json": ["json", "jsonc", "json5"],
  image: ["png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "avif"],
  "file-text": ["md", "txt", "toml", "yaml", "yml", "csv", "log"],
};

const ICON_OF_EXTENSION: ReadonlyMap<string, string> = new Map(
  Object.entries(BY_ICON).flatMap(([icon, extensions]) => extensions.map((e): [string, string] => [e, icon])),
);

/**
 * The icon name of the file at `path` by its extension (`file` when unknown or none), or `folder`
 * when `dir`. Never throws: any string is a path.
 */
export function fileIconOf(path: string, dir = false): string {
  if (dir) return "folder";
  const slash = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  const dot = path.lastIndexOf(".");
  const extension = dot > slash ? path.slice(dot + 1).toLowerCase() : "";
  return ICON_OF_EXTENSION.get(extension) ?? "file";
}
