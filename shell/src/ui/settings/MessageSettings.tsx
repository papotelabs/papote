// Settings › This workspace › Messages: how long `papote.send_message` with `wait` waits for the
// other conversation's answer (see state/messageSettings.ts for the range), a LimitsForm card: the
// field shows the snapshot until the person types; Save checks it and sends one `settings.set`.

import type { Workspace } from "@bindings/Workspace";
import { MESSAGE_FIELDS, isMessageDefault, saveMessages } from "../../state/messageSettings";
import { mss } from "./messageSettingsStrings";
import { LimitsForm } from "./LimitsForm";

/** The id of the card, and the address fragment a link may use. */
export const MESSAGE_ANCHOR = "message-settings";

/** The Messages card: the wait for another conversation's answer. */
export function MessageSettings(props: { workspace: Workspace }) {
  return (
    <LimitsForm
      workspace={props.workspace}
      fields={MESSAGE_FIELDS}
      isDefault={isMessageDefault}
      id={MESSAGE_ANCHOR}
      action="save-message-settings"
      title={mss("title")}
      intro={mss("intro")}
      word={mss}
      labelOf={(key) => mss(`${key}.label`)}
      hintOf={(key) => mss(`${key}.hint`)}
      save={saveMessages}
    />
  );
}
