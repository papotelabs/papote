// The inline rename of a tab (Tabs.tsx): the tab's label in a field, focused with its text
// selected. Enter or leaving the field commits, Escape cancels; an empty or unchanged name is a
// cancel (renameEnd.ts). The field is the caller's only while `editing` is set. A view's tab
// takes the focus only as focusGate.ts allows.

import { createSignal, untrack } from "solid-js";
import { autoFocusField } from "./autoFocus";
import { FOCUS_INSET } from "./look";
import { cx } from "./native";
import { maxLengthOf } from "../../plugins/components";
import { fieldKeepsKey, renameEnd, RENAME_MAX, type RenameEnd } from "./renameEnd";
import { tabText } from "./tabStrings";

const RENAME_FIELD = cx(
  "ui-tab-rename mx-[0.35rem] my-[0.2rem] min-inline-0 max-inline-[16rem] rounded-sm border border-accent bg-surface px-[0.35rem] py-[0.1rem] text-xs font-normal text-text",
  FOCUS_INSET,
);

export interface TabRenameProps {
  label: string;
  maxLength?: number;
  /** A plugin view's tab: its view's root (autoFocus.ts, focusGate.ts). */
  focusRoot?: () => Element | undefined;
  /** Called once: the new name, or a cancel; `byKey`: Enter or Escape (focus goes back to the tab). */
  onEnd: (end: RenameEnd, byKey: boolean) => void;
}

export function TabRename(props: TabRenameProps) {
  let done = false;
  const was = untrack(() => props.label);
  // The length typed, once the person types; the label's until then.
  const [typed, setTyped] = createSignal<number>();
  const length = () => typed() ?? was.length;
  const end = (el: HTMLInputElement, how: "commit" | "cancel", byKey: boolean) => {
    if (done) return;
    done = true;
    props.onEnd(how === "cancel" ? { kind: "cancel" } : renameEnd(el.value, was), byKey);
  };
  return (
    <input
      ref={(el) => { autoFocusField(el, props.focusRoot); }}
      type="text"
      class={RENAME_FIELD}
      // The name as it was when the rename began: a label the view changes meanwhile (a program's
      // title) does not overwrite what is being typed.
      value={was}
      maxLength={maxLengthOf(props.maxLength) ?? RENAME_MAX}
      size={Math.min(Math.max(length(), 8), 32)}
      aria-label={tabText("rename", { label: props.label })}
      data-action="rename-tab"
      data-own-escape="true"
      spellcheck={false}
      autocomplete="off"
      onInput={(e) => { setTyped(e.currentTarget.value.length); }}
      // Native, not delegated: the strip listens on its own element, before the document.
      on:keydown={(e) => {
        if (e.isComposing) return;
        if (fieldKeepsKey(e)) e.stopPropagation();
        if (e.key === "Enter") {
          e.preventDefault();
          end(e.currentTarget, "commit", true);
        } else if (e.key === "Escape") {
          e.preventDefault();
          end(e.currentTarget, "cancel", true);
        }
      }}
      onBlur={(e) => { end(e.currentTarget, "commit", false); }}
      on:pointerdown={(e) => { e.stopPropagation(); }}
    />
  );
}
