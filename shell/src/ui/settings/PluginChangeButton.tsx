// Add or Remove for one plugin in one workspace: the button, and the confirmation it opens
// (PluginChangeDialog), mounted only while open. Focus goes back to the button when it closes; if
// the button left with its card (a plugin removed from "This workspace's plugins"), to the page's
// `[data-refocus]` element, the Marketplace's search field.
// Remove is off while other added plugins require it (`blockedBy`); `describedBy` names the note
// that says which (RequiredByNote). A card whose right-click menu offers the same Add or Remove
// passes a `control` (createPluginChange) and opens the confirmation through it.

import type { PluginRef } from "@bindings/PluginRef";
import type { Emphasis, Size, Tone } from "@papote/plugin";
import { Show, createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import { mx } from "../../state/marketStrings";
import { PluginChangeDialog, type PluginChange } from "./PluginChangeDialog";
import { Button } from "../lib";

/** Whether a button's confirmation is open, for the button and whatever else opens it (a menu). */
export interface PluginChangeControl {
  opened: Accessor<boolean>;
  open: () => void;
  close: () => void;
}

export function createPluginChange(): PluginChangeControl {
  const [opened, setOpened] = createSignal(false);
  return { opened, open: () => { setOpened(true); }, close: () => { setOpened(false); } };
}

export function PluginChangeButton(props: {
  change: PluginChange;
  /** The button's look: Add is the primary action where it stands. */
  tone?: Tone;
  size?: Size;
  emphasis?: Emphasis;
  blockedBy?: readonly PluginRef[];
  describedBy?: string;
  /** Opens the confirmation from elsewhere too; one of the button's own otherwise. */
  control?: PluginChangeControl;
}) {
  // eslint-disable-next-line solid/reactivity -- the control is the button's for its life
  const control = props.control ?? createPluginChange();
  const open = control.opened;
  let button: HTMLButtonElement | undefined;
  /** The Settings page the button was pressed on, for focus when the button is gone. */
  let page: HTMLElement | undefined;
  /**
   * When nothing has focus (the button is gone): the same plugin's Add or Remove where its card was
   * drawn again, else the page's `[data-refocus]` element.
   */
  const refocusPage = () => {
    const p = page;
    const plugin = props.change.plugin;
    queueMicrotask(() => {
      if (!p?.isConnected) return;
      const active = document.activeElement;
      if (active !== null && active !== document.body && active.isConnected) return;
      const card = `[data-plugin="${CSS.escape(plugin)}"]`;
      const again = p.querySelector<HTMLButtonElement>(`${card} [data-action="add-plugin"], ${card} [data-action="remove-plugin"]`);
      if (again !== null && !again.disabled) again.focus();
      else p.querySelector<HTMLElement>("[data-refocus]")?.focus();
    });
  };
  // On "This workspace's plugins" a removed plugin's card goes, with the dialog if it is still open
  // (then its onClose never runs) or with the button focus went back to.
  onCleanup(() => {
    if (open() || (button !== undefined && document.activeElement === button)) refocusPage();
    // A shared control must not open the next button drawn in its place (Remove, once added).
    control.close();
  });
  // Opened, from the button or a menu: the page focus returns to if the button goes meanwhile.
  createEffect(on(open, (isOpen) => { if (isOpen) page = button?.closest<HTMLElement>("[data-settings-page]") ?? undefined; }));
  const blocked = () => props.change.mode === "remove" && (props.blockedBy?.length ?? 0) > 0;
  const words = () => ({ name: props.change.name, workspace: props.change.workspaceName });
  const label = () => mx(props.change.mode === "add" ? "card.addToLabel" : "card.removeLabel", words());
  return (
    <>
      <Button
        ref={button}
        tone={props.tone}
        size={props.size}
        emphasis={props.emphasis}
        aria-haspopup="dialog"
        aria-label={label()}
        aria-describedby={blocked() ? props.describedBy : undefined}
        title={blocked() ? undefined : label()}
        disabled={blocked()}
        data-action={props.change.mode === "add" ? "add-plugin" : "remove-plugin"}
        onPress={() => { control.open(); }}
      >
        {props.change.mode === "add" ? mx("card.addTo", words()) : mx("card.remove")}
      </Button>
      <Show when={open()}>
        <PluginChangeDialog
          change={props.change}
          onClose={() => {
            control.close();
            // The button may be gone (a plugin just removed changes or removes the card).
            if (button?.isConnected) button.focus();
            else refocusPage();
          }}
        />
      </Show>
    </>
  );
}
