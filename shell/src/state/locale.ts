// The locale the shell tells plugin views (`init.locale`). Papote has no language setting yet, so
// it is the browser's (`navigator.language`), followed live: the webview fires `languagechange`
// when the OS language changes.

import { createSignal } from "solid-js";

/** The browser's language, `en` where there is none (tests, a webview that gives none). */
function read(): string {
  return typeof navigator !== "undefined" && navigator.language ? navigator.language : "en";
}

const [locale, setLocale] = createSignal(read());

if (typeof window !== "undefined") {
  window.addEventListener("languagechange", () => setLocale(read()));
}

/** The locale as a BCP 47 tag (`fr-FR`), following the browser's language. */
export const currentLocale = locale;
