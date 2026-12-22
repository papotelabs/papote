// What the HTML picture's cleaner takes out besides handlers and links (picture.ts): SVG animation
// elements, which can rewrite a link or a handler after the page is cleaned (`<set attributeName="href">`),
// and CSS `url()` (and `image()`, `image-set()`) in a style sheet or a `style` attribute. Kept apart
// from picture.ts, which needs a browser, so Node tests reach them.

/** SVG elements that animate attributes: removed with what they hold. */
export const ANIMATIONS = "animate, set, animateTransform, animateMotion";

/** A CSS function that names something to load. The address may hold escapes or quotes, so up to the next `)` goes. */
const LOADING_FUNCTION = /(?:url|image|image-set)\s*\([^)]*\)/gi;

/** An escaped letter of `url` (`u\72l(`) the tokenizer reads as the function. */
const ESCAPED_FUNCTION = /\\[0-9a-f]{1,6}\s*[a-z]*\s*\(/i;

/**
 * CSS with every loading function replaced by `none`. A value written with an escape before a `(`
 * is dropped whole (`""`): it may be one of them in disguise.
 */
export function stripCssUrls(css: string): string {
  if (ESCAPED_FUNCTION.test(css)) return "";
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
