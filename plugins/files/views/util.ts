// Small helpers the Files views share: the SDK's, and the `file:` link of a path.

export { isObject, reason } from "@papote/plugin/view";

/**
 * The `file:` link of a workspace path: only what the backend's parser would read otherwise is
 * escaped (`%`, `#`, `\` and control characters), so `C#/100%.md` stays one path and the link
 * stays readable in a prompt. The backend's `links::file_link` writes the same.
 */
export function fileUri(path: string): string {
  const escaped = path.replace(/[%#\\\u0000-\u001f\u007f]/g, (c) => {
    const hex = (c.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(2, "0");
    return "%" + hex;
  });
  return "file:" + escaped;
}
