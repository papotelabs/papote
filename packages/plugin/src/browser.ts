// `ui-browser`'s contract (wiki: Browser plugin, "5. The lent widget" and piece 11). The shell
// draws it: the person's page of the headless browser, streamed as frames from the core, never a
// frame of the site. No pixel crosses to the view, only these props and events.

/**
 * The props of a `ui-browser`.
 *
 * - `page`: whose page is drawn: `"person"` (the default), the person's own page, which takes
 *   their pointer and keys (their active tab); `{ tab: 3 }`, one of the person's tabs (`t3`), the
 *   same; or `{ conversation: "c_…" }`, an agent's page, watched read-only.
 *   The core streams only for a view the manifest marks `actsForPerson`, of a plugin granted
 *   `host: browser`; another view draws the refusal.
 * - `label`: the page's accessible name ("The page, as the browser shows it" when absent).
 * - `quality`: JPEG quality of the frames, 1 to 100 (70 when absent).
 *
 * Opening an address, Back, Forward and Reload are the plugin's backend's to ask (`browser.open`,
 * `browser.navigate`): the widget draws and relays input; the view draws the bar.
 */
export interface BrowserProps {
  page?: "person" | { tab: number } | { conversation: string };
  label?: string;
  quality?: number;
  /**
   * For an agent's page: `true` takes it over (it then takes the person's pointer and keys, and
   * its agent's calls answer `page-in-use`), `false` releases it. The view owns it; the shell
   * tells `held` when it changed. Unmounting the widget, or a new `page`, releases the page.
   */
  takeOver?: boolean;
}

/**
 * The events of a `ui-browser`:
 * - `live`: the page opened (`true`) or closed (`false`): no page is open until the backend
 *   opens one.
 * - `error`: the stream was refused (`refused`, with the core's words).
 */
export interface BrowserEvents {
  live: { live: boolean };
  /** Whether the person holds the agent's page now (after `takeOver`, or a release). */
  held: { held: boolean };
  /** `refused`: the stream; `take-over`: taking over or releasing failed (another window holds it). */
  error: { code: "refused" | "take-over"; message: string };
}
