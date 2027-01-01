// What the settings that save at once say in place of a Save button: "Saving…" while a save runs,
// "Saved." once the last went through, in an `<output>` (a status, read out by screen readers);
// why a save failed, beside it as an alert. `lostToast` says a save that went wrong after the page
// moved to another workspace or plugin, which the page can no longer show on its field.

import { Show } from "solid-js";
import type { SaveStatus as Status } from "../../state/fieldSaves";
import { toasts } from "../../state/toasts";
import { InvestigateError } from "../InvestigateButton";
import { sst } from "./saveStatusStrings";
import { SAVE_PINNED, WS_ACTIONS } from "./look";

export function SaveStatus(props: {
  status: Status;
  /** Why the last save failed, in the card's words; null when it did not. */
  failed: string | null;
  /** The area an Investigate press names. */
  area: string;
  plugin?: string;
  "data-save-status"?: string;
  /**
   * A long form: a failure held at the bottom of the view (SAVE_PINNED), with Investigate. "Saved."
   * is drawn in the row of the field saved (SettingRow's `saved`): held there it covered the row
   * scrolled under it (QA: "Saved. to default"). The status stays here for screen readers.
   */
  pinned?: boolean;
}) {
  const quiet = () => props.pinned === true && props.failed === null;
  return (
    <div class={props.pinned === true ? SAVE_PINNED : WS_ACTIONS} data-quiet={quiet() ? "" : undefined}>
      <Show when={props.failed}>
        {(m) => <><p class="text-xs text-bad-text" role="alert" data-save-error="">{m()}</p><InvestigateError surface="settings" area={props.area} message={m()} plugin={props.plugin} /></>}
      </Show>
      <SaveStatusLine status={props.status} data-save-status={props["data-save-status"]} unseen={props.pinned === true} />
    </div>
  );
}

/** The status alone, for a card whose actions row holds more (Clear, Use default). `unseen`: read out, not drawn. */
export function SaveStatusLine(props: { status: Status; "data-save-status"?: string; unseen?: boolean }) {
  return (
    // A line's height kept while empty, so "Saved." appearing moves nothing below it.
    <output class={props.unseen === true ? "sr-only" : "block min-h-4 text-xs text-muted"} data-save-status={props["data-save-status"] ?? ""} data-state={props.status ?? "idle"}>
      {props.status === null ? "" : sst(props.status)}
    </output>
  );
}

/** The owner of the toasts below: one per place and field, a newer one replacing it. */
const OWNER = {};

/** A save for a place the page left went wrong: said in a toast, since no field of it is drawn. */
export function lostToast(id: string, text: string, reason: string): void {
  toasts.pushView(OWNER, id, sst("from"), { text, tone: "danger", cause: reason }, null);
}
