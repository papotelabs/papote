// The "?" after "What reaches you"'s title: a small popover saying what the Toast, Sound and
// System columns mean (the System column was not understood). The popover is the library's
// (Escape, a press outside, a second press, focus back to the button); it sets the button's
// aria-expanded and aria-haspopup. Drawn beside the h2, never in it, so the section keeps its name.

import { For, createSignal, createUniqueId } from "solid-js";
import { ns, type NotificationSettingsKey } from "../../state/notificationStrings";
import { IconButton, Popover } from "../lib";
import { NK_HELP, NK_HELP_LIST } from "./notificationsLook";

const COLUMNS: readonly { term: NotificationSettingsKey; text: NotificationSettingsKey; column: string }[] = [
  { term: "kinds.toast", text: "kinds.help.toast", column: "toast" },
  { term: "kinds.sound", text: "kinds.help.sound", column: "sound" },
  { term: "kinds.desktop", text: "kinds.help.desktop", column: "desktop" },
];

export function NotificationColumnsHelp() {
  const [open, setOpen] = createSignal(false);
  const [button, setButton] = createSignal<HTMLButtonElement>();
  const panelId = `nk-help-${createUniqueId()}`;
  return (
    <span class={NK_HELP}>
      <IconButton
        ref={setButton}
        size="small"
        icon="circle-help"
        label={ns("kinds.help")}
        aria-controls={open() ? panelId : undefined}
        data-action="columns-help"
        onPress={() => setOpen((o) => !o)}
      />
      <Popover
        id={panelId}
        open={open()}
        anchor={button()}
        placement="bottom-start"
        width={22}
        label={ns("kinds.help")}
        data-columns-help=""
        onClose={() => setOpen(false)}
      >
        <dl class={NK_HELP_LIST}>
          <For each={COLUMNS}>
            {(c) => (
              <div data-column={c.column}>
                <dt>{ns(c.term)}</dt>
                <dd>{ns(c.text)}</dd>
              </div>
            )}
          </For>
        </dl>
      </Popover>
    </span>
  );
}
