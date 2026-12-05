// An HTML mockup's style sheets, made to apply inside its own box: the page is drawn in a shadow
// root, under two wrappers standing for `<html>` and `<body>`, so the sheets' `html`, `body` and
// `:root` selectors are pointed at them. Media queries are decided here, against the mockup's own
// width (the frame's window is wider), and `@import` is dropped: nothing is loaded.
//
// Pure text work on top of the browser's own CSS parser (a `CSSStyleSheet`), so a sheet the
// browser cannot read is read as the browser would, and the rules come out as it writes them.

export const HTML_CLASS = "mk-html";
export const BODY_CLASS = "mk-body";

/** A selector with `html`, `body` and `:root` pointed at the wrappers. */
export function rewriteSelector(selector: string): string {
  return selector
    .replace(/:root\b/gi, `.${HTML_CLASS}`)
    .replace(/(^|[\s>+~,(])html(?=$|[\s>+~,.:#[)])/gi, `$1.${HTML_CLASS}`)
    .replace(/(^|[\s>+~,(])body(?=$|[\s>+~,.:#[)])/gi, `$1.${BODY_CLASS}`);
}

export interface MediaContext {
  width: number;
  height: number;
  dark: boolean;
}

/** A length in a media query, in pixels: `px`, `em` and `rem` (16px), or none. */
function px(value: string): number | null {
  const m = /^(-?[\d.]+)\s*(px|em|rem)?$/i.exec(value.trim());
  if (!m) return null;
  const n = Number(m[1]);
  return m[2] && m[2].toLowerCase() !== "px" ? n * 16 : n;
}

/** Whether `width op bound` holds, `op` being one of `<=`, `>=`, `<` and `>`. */
function compare(op: string, width: number, bound: number): boolean {
  if (op === "<=") return width <= bound;
  if (op === ">=") return width >= bound;
  return op === "<" ? width < bound : width > bound;
}

/** One `(feature: value)`: whether it holds for the mockup. A feature not known here does not. */
function feature(text: string, at: MediaContext): boolean {
  const m = /^\(\s*([a-z-]+)\s*(?::([^)]*))?\)$/i.exec(text.trim());
  if (!m) return false;
  const name = (m[1] ?? "").toLowerCase();
  const value = (m[2] ?? "").trim().toLowerCase();
  const length = px(value);
  switch (name) {
    case "min-width": return length !== null && at.width >= length;
    case "max-width": return length !== null && at.width <= length;
    case "min-height": return length !== null && at.height >= length;
    case "max-height": return length !== null && at.height <= length;
    case "prefers-color-scheme": return value === (at.dark ? "dark" : "light");
    case "orientation": return value === (at.width >= at.height ? "landscape" : "portrait");
    case "hover": case "any-hover": return value === "hover";
    case "pointer": case "any-pointer": return value === "fine";
    case "prefers-reduced-motion": return value === "no-preference";
    default: return false;
  }
}

/**
 * Whether a media query list holds for the mockup: `screen` and `all` do, `print` does not; `and`,
 * `not`, `only` and commas are read; range syntax (`width >= 600px`) is read for widths.
 */
export function mediaMatches(query: string, at: MediaContext): boolean {
  const list = query.trim() === "" ? ["all"] : query.split(",");
  return list.some((one) => {
    let text = one.trim().toLowerCase();
    let negate = false;
    if (text.startsWith("not ")) {
      negate = true;
      text = text.slice(4);
    }
    if (text.startsWith("only ")) text = text.slice(5);
    const parts = text.split(/\sand\s/);
    const holds = parts.every((part) => {
      const p = part.trim();
      if (p === "all" || p === "screen") return true;
      if (p === "print" || p === "speech") return false;
      const range = /^\(\s*width\s*(<=|>=|<|>)([^)]+)\)$/.exec(p);
      if (range) {
        const n = px(range[2] ?? "");
        if (n === null) return false;
        return compare(range[1] ?? ">", at.width, n);
      }
      return feature(p, at);
    });
    return negate ? !holds : holds;
  });
}

/** The rules of a sheet as text, selectors rewritten, media queries decided, imports dropped. */
function rulesText(rules: CSSRuleList, at: MediaContext): string {
  let out = "";
  for (const rule of Array.from(rules)) {
    if (rule instanceof CSSStyleRule) {
      const inner = rule.cssRules.length > 0 ? rulesText(rule.cssRules, at) : "";
      out += `${rewriteSelector(rule.selectorText)} { ${rule.style.cssText} ${inner}}\n`;
    } else if (rule instanceof CSSMediaRule) {
      if (mediaMatches(rule.media.mediaText, at)) out += rulesText(rule.cssRules, at);
    } else if (rule instanceof CSSSupportsRule) {
      out += `@supports ${rule.conditionText} {\n${rulesText(rule.cssRules, at)}}\n`;
    } else if (rule instanceof CSSImportRule) {
      continue;
    } else if (typeof CSSLayerBlockRule !== "undefined" && rule instanceof CSSLayerBlockRule) {
      out += `@layer ${rule.name} {\n${rulesText(rule.cssRules, at)}}\n`;
    } else {
      // @keyframes, @font-face, @layer statements, @property: kept as written.
      out += `${rule.cssText}\n`;
    }
  }
  return out;
}

/** The mockup's style sheets as one sheet for its shadow root. */
export function mockupSheet(texts: readonly string[], at: MediaContext): CSSStyleSheet {
  const read = new CSSStyleSheet();
  // `replaceSync` ignores `@import` by itself; a sheet that fails to read is left out.
  try {
    read.replaceSync(texts.join("\n"));
  } catch {
    return new CSSStyleSheet();
  }
  const out = new CSSStyleSheet();
  try {
    out.replaceSync(rulesText(read.cssRules, at));
  } catch {
    return read;
  }
  return out;
}
