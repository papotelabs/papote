// Add or Remove for one plugin in one workspace: the button, and the confirmation it opens
// (PluginChangeDialog), mounted only while open. Focus goes back to the button when it closes; if
// the button left with its card (a plugin removed from "This workspace's plugins"), to the page's
// `[data-refocus]` element, the Marketplace's search field.
// Remove is off while other added plugins require it (`blockedBy`); `describedBy` names the note
// that says which (RequiredByNote).

import type { PluginRef } from "@bindings/PluginRef";
import type { Emphasis, Size, Tone } from "@papote/plugin";
import { Show, createSignal, onCleanup } from "solid-js";
import { PluginChangeDialog, type PluginChange } from "./PluginChangeDialog";
import { Button } from "../lib";

export function PluginChangeButton(props: {
  change: PluginChange;
  /** The button's look: Add is the primary action where it stands. */
  tone?: Tone;
  size?: Size;
  emphasis?: Emphasis;
  blockedBy?: readonly PluginRef[];
  describedBy?: string;
}) {
  const [open, setOpen] = createSignal(false);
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
  onCleanup(() => { if (open() || (button !== undefined && document.activeElement === button)) refocusPage(); });
  const blocked = () => props.change.mode === "remove" && (props.blockedBy?.length ?? 0) > 0;
  const label = () =>
    props.change.mode === "add"
      ? `Add ${props.change.name} to ${props.change.workspaceName}`
      : `Remove ${props.change.name} from ${props.change.workspaceName}`;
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
        onPress={() => {
          page = button?.closest<HTMLElement>("[data-settings-page]") ?? undefined;
          setOpen(true);
        }}
      >
        {props.change.mode === "add" ? `Add to ${props.change.workspaceName}…` : "Remove…"}
      </Button>
      <Show when={open()}>
        <PluginChangeDialog
          change={props.change}
          onClose={() => {
            setOpen(false);
            // The button may be gone (a plugin just removed changes or removes the card).
            if (button?.isConnected) button.focus();
            else refocusPage();
          }}
        />
      </Show>
    </>
  );
}
