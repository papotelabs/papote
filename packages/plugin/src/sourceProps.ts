// What `ui-image` and `ui-pdf` share: both read their bytes through a handler of the view's own
// plugin, named by `source`, and receive them as padded base64. Internal: not exported by the SDK.

/** A handler name: dot-separated words, the same rule as the editor's and the diff's `source`. */
export const HANDLER = /^[A-Za-z][A-Za-z0-9_-]*(\.[A-Za-z][A-Za-z0-9_-]*)*$/;

/** Standard base64 characters with at most two `=` of padding (the length is checked apart). */
export const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;

export const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/**
 * Why the props of a component that reads its bytes through `source` cannot read them, or null:
 * not an object, no `label` (blank counts as none), a `source` that is no handler name, `args` not
 * an object, `rev` neither text nor a finite number. Each message starts with `tag`; `labelName`
 * names the label in its message (`label (the alt text)` for `ui-image`).
 */
export function sourcePropsProblem(tag: string, props: unknown, labelName = "label"): string | null {
  if (!isObject(props)) return `${tag}: props must be an object.`;
  if (typeof props.label !== "string" || props.label.trim() === "") return `${tag}: ${labelName} is required.`;
  if (typeof props.source !== "string" || !HANDLER.test(props.source)) return `${tag}: source must name a handler of the view's plugin.`;
  if (props.args !== undefined && props.args !== null && !isObject(props.args)) return `${tag}: args must be an object.`;
  const rev = props.rev;
  if (rev !== undefined && rev !== null && typeof rev !== "string" && !(typeof rev === "number" && Number.isFinite(rev))) {
    return `${tag}: rev must be a string or a number.`;
  }
  return null;
}
