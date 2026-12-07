// `ui-split-button`: a main action and a caret that opens a menu of the others (Start, with Stop
// and Restart under it). The two halves are one pill, so they read as one control.

import { For, createSignal, splitProps } from "solid-js";
import type { SplitOption, Tone } from "@papote/plugin";
import { Button, IconButton } from "../Button";
import { Menu, MenuItem } from "../Menu";
import { classes, type Native } from "../native";

export interface SplitButtonProps extends Native<HTMLDivElement> {
  /** The main button's label. */
  text: string;
  icon?: string;
  tone?: Tone;
  disabled?: boolean;
  options: readonly SplitOption[];
  /** The caret's accessible name and the menu's. */
  menuLabel?: string;
  onPress?: () => void;
  onSelect?: (key: string) => void;
}

export function SplitButton(props: SplitButtonProps) {
  const [own, rest] = splitProps(props, ["text", "icon", "tone", "disabled", "options", "menuLabel", "onPress", "onSelect", "class"]);
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLElement>();
  const name = () => own.menuLabel ?? "More actions";
  return (
    <div {...rest} role="group" class={classes("ui-split-button inline-flex flex-none items-stretch", own.class)}>
      <Button tone={own.tone} icon={own.icon} disabled={own.disabled} class="rounded-e-none" onPress={() => { own.onPress?.(); }}>
        {own.text}
      </Button>
      <IconButton
        icon="chevron-down"
        label={name()}
        tone={own.tone}
        size="small"
        disabled={own.disabled || own.options.length === 0}
        ref={setAnchor}
        class="rounded-s-none border-border-strong"
        onPress={() => { setOpen(!open()); }}
      />
      <Menu open={open()} anchor={anchor()} label={name()} onClose={() => { setOpen(false); }}>
        <For each={own.options}>
          {(o) => <MenuItem label={o.label} icon={o.icon} detail={o.detail} danger={o.danger} disabled={o.disabled} onSelect={() => { own.onSelect?.(o.key); }} />}
        </For>
      </Menu>
    </div>
  );
}
