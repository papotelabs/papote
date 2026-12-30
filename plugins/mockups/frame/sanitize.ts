// What the HTML picture's cleaner takes out besides handlers and links (picture.ts): SVG animation
// elements, which can rewrite a link or a handler after the page is cleaned (`<set attributeName="href">`),
// and CSS `url()` (and `image()`, `image-set()`) in a style sheet or a `style` attribute. Kept apart
// from picture.ts, which needs a browser, so Node tests reach them.

/** SVG elements that animate attributes: removed with what they hold. */
export const ANIMATIONS = "animate, set, animateTransform, animateMotion";

/** A CSS function that names something to load. The address may hold escapes or quotes, so up to the next `)` goes. */
const LOADING_FUNCTION = /(?:url|image|image-set)\s*\([^)]*\)/gi;

/** A hex digit, as `[0-9a-f]` reads it with the `i` flag. */
const isHex = (c: string): boolean => (c >= "0" && c <= "9") || (c >= "a" && c <= "f") || (c >= "A" && c <= "F");
/** A letter, as `[a-z]` reads it with the `i` flag and no `u` flag: ASCII only. */
const isLetter = (c: string): boolean => (c >= "a" && c <= "z") || (c >= "A" && c <= "Z");
const SPACE = /\s/;
/** White space, as `\s` reads it. `c` is one character: no backtracking. */
const isSpace = (c: string): boolean => c !== "" && SPACE.test(c);

/** Where the run of characters `is` takes, from `at`, ends. */
function skip(css: string, at: number, is: (c: string) => boolean): number {
  let i = at;
  while (i < css.length && is(css.charAt(i))) i++;
  return i;
}

/** Whether `/\\[0-9a-f]{1,6}\s*[a-z]*\s*\(/i` matches at `at`, the place of a `\`: each count of hex digits is tried. */
function escapedFunctionAt(css: string, at: number): boolean {
  let hexEnd = at + 1;
  while (hexEnd < at + 7 && isHex(css.charAt(hexEnd))) hexEnd++;
  for (let end = at + 2; end <= hexEnd; end++) {
    // White space, letters and white space are told apart by their first character: taking each run whole is exact.
    const open = skip(css, skip(css, skip(css, end, isSpace), isLetter), isSpace);
    if (css.charAt(open) === "(") return true;
  }
  return false;
}

/**
 * Whether `css` holds an escaped letter of `url` (`u\72l(`) the tokenizer reads as the function: a
 * `\`, 1 to 6 hex digits, white space, letters, white space and `(`. In linear time: what is
 * scanned from one `\` ends at the next, which is none of these.
 */
function hasEscapedFunction(css: string): boolean {
  for (let at = css.indexOf("\\"); at >= 0; at = css.indexOf("\\", at + 1)) {
    if (escapedFunctionAt(css, at)) return true;
  }
  return false;
}

/**
 * CSS with every loading function replaced by `none`. A value written with an escape before a `(`
 * is dropped whole (`""`): it may be one of them in disguise.
 */
export function stripCssUrls(css: string): string {
  if (hasEscapedFunction(css)) return "";
  return css.replace(LOADING_FUNCTION, "none");
}

/** The pieces of the parsed page the cleaner touches. */
interface Cleanable {
  querySelectorAll(selector: string): Iterable<{ remove(): void; setAttribute(name: string, value: string): void; getAttribute(name: string): string | null }>;
}

/** Takes the animation elements out of a page and the loading functions out of its `style` attributes. */
export function sanitizePage(page: Cleanable): void {
  for (const el of Array.from(page.querySelectorAll(ANIMATIONS))) el.remove();
  for (const el of Array.from(page.querySelectorAll("[style]"))) el.setAttribute("style", stripCssUrls(el.getAttribute("style") ?? ""));
}
