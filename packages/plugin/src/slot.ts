// `ui-slot`: another plugin's view drawn in place (wiki: Plugin runtime, "Slots that plugins
// offer"; Dashboard plugin, "How a panel is drawn"). Its props, its one event and its one command;
// the entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in components.ts.

/**
 * Another plugin's contribution to `slot`, drawn in place, in its own worker; the owner never sees
 * its tree.
 *
 * - **`shell.viewer`**: `context` `{ name, path?, mime, size?, source, viewer? }` (`viewer`: the
 *   person's choice, `<plugin>.<id>`, as `?viewer=` names it); the best match is drawn, and
 *   `fallback` when none matches.
 * - **A view slot of the hosting view's own plugin** (`dashboard.panel` in the Dashboard's view):
 *   `contribution`, `<plugin>.<id>`, names the one contributor to run (`runner.runs`), and
 *   `context` (an object) is its view's context, sent again as `context` when it changes. A
 *   different `contribution` starts another worker. `fallback` shows when that plugin is not added
 *   or lends no such view. Whether it is offered now (its `when`, its plugin failed) is the owner's
 *   to know from `slot.list`. The view may write its settings back: see {@link SlotEvents}.
 * - **`shell.widget`**: any plugin's view may place a widget another added plugin declares in its
 *   manifest's `shell.widget` (`id`, `view`, `props`). `contribution`, `<plugin>.<id>`, names it;
 *   `context` is the props it takes, as the widget declares them: the shell drops a key it does
 *   not declare and a value of the wrong type (`string`, `number`, `integer`, `boolean`,
 *   `object`, `array`), each with a console warning naming the plugin and widget. The widget runs
 *   in its own worker, `init` carrying `slot: "shell.widget"` and the checked props as its
 *   context (`onInit`), sent again through `onContext` when they change. `fallback` shows when
 *   the widget or its plugin is not found or not added.
 * - **Any other slot** (another plugin's, a core slot not hosted): `fallback`.
 */
export interface SlotProps {
  slot: string;
  contribution?: string;
  /** At most {@link SLOT_CONTEXT_MAX_BYTES}, or {@link OWNED_SLOT_CONTEXT_MAX_BYTES} in a slot of the view's own plugin. */
  context?: unknown;
  layout?: "stack" | "row";
  fallback?: string;
  /**
   * How deep the lent view's headings start under the owner's own: an integer from 0 to
   * {@link SLOT_HEADING_OFFSET_MAX}, added to each of the lent view's heading levels (a
   * `ui-heading`, a `ui-card`'s title, `ui-markdown`'s `#`, the titles of `ui-empty` and
   * `ui-error-state`, which are level 2), at most `h6`. With 2 under a panel titled at level 3, the
   * lent view's level 2 is an `h4`. It counts on top of the owner's own offset. Absent, or anything
   * else than an integer, is 0; under 0 is 0, over the most is the most. Only the owner's node says
   * it: the lent view cannot read or change it.
   */
  headingOffset?: number;
}

/** The most a `ui-slot`'s `headingOffset` adds: level 2, the default, is then an `h6`. */
export const SLOT_HEADING_OFFSET_MAX = 4;

/**
 * The most a `ui-slot`'s `context` may weigh, as JSON text in UTF-8: 4 KiB in a core slot
 * (`shell.viewer`, `shell.widget`; the widget of the placing view's own plugin gets 20 KiB), 20 KiB in a view slot the hosting view's own plugin owns (a Dashboard
 * panel: its `config`, up to 16 KiB, with the other fields). Over it, the shell runs no view in
 * the slot and shows that it failed; the lent view never gets a context cut short.
 */
export const SLOT_CONTEXT_MAX_BYTES = 4096;
export const OWNED_SLOT_CONTEXT_MAX_BYTES = 20480;

/**
 * `config`: the hosted view asked to save its own settings (`saveConfig` in the view toolkit;
 * wiki: Dashboard plugin, decision 6). `request` is the shell's id for it; `config` the object the
 * view sent, untrusted. Answer it with the slot's `config-result` command
 * ({@link SlotCommands}); a request left unanswered fails in the view after 15 s. A view that
 * does not listen to `config` has its requests refused at once.
 */
export interface SlotEvents {
  config: { request: string; config: Record<string, unknown> };
}

/**
 * `config-result`: the host's answer to a `config` event: no `error` when it saved the settings
 * (it then sends the new ones in `context`), else `error`, one line the view can show ("Too
 * large: at most 16 KB"). An unknown or already answered `request` is ignored.
 */
export interface SlotCommands {
  "config-result": { request: string; error?: string };
}
