// `ui-dialog`, a native modal `<dialog>` (the browser keeps focus in it and makes the rest
// inert), and `ui-tooltip`, shown on hover or keyboard focus of its target (not over the popover
// or menu the target opens: tipGate.ts). The caller owns a
// dialog's `open`; Escape, a press on the backdrop and the close button call `onClose` with the
// reason, and the caller closes it. Focus goes back to what had it.

import { Show, createEffect, createSignal, createUniqueId, on, onCleanup, splitProps, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { IconButton } from "./Button";
import { firstFocus } from "./dialogFocus";
import { lib } from "./libStrings";
import { OVERLAY } from "./look";
import type { CloseReason } from "./Menu";
import { classes, cx, type Native } from "./native";
import { boxOf, layerFor, usePosition } from "./overlay";
import { TipGate } from "./tipGate";

/** A native modal `<dialog>` on the mockup's scrim; its box has no padding (see the click below). */
const DIALOG = cx(
  "ui-dialog m-auto max-block-[calc(100%-2*var(--space-5))] flex-col gap-4 overflow-auto rounded-lg border-0 bg-surface p-0 text-inherit shadow-card",
  "open:flex open:animate-dialog motion-reduce:open:animate-none backdrop:bg-backdrop",
);
const DIALOG_SIZE: Record<NonNullable<DialogProps["size"]>, string> = {
  small: "inline-[min(26rem,calc(100%-2*var(--space-5)))]",
  regular: "inline-[min(34rem,calc(100%-2*var(--space-5)))]",
  wide: "inline-[min(40rem,calc(100%-2*var(--space-5)))]",
  large: "inline-[min(52rem,calc(100%-2*var(--space-5)))]",
};
const TOOLTIP = cx(
  OVERLAY,
  "ui-tooltip pointer-events-none max-inline-[18rem] rounded-sm bg-tip-bg px-2 py-[0.3rem] text-xs leading-[1.35] text-tip-text shadow-pop",
);

export interface DialogProps extends Omit<Native<HTMLDialogElement>, "tabindex"> {
  open: boolean;
  title: string;
  /** `small` for a question with two answers; `regular` (the default) for a form; `wide` for a list; `large` (shell only) for a form beside its preview. */
  size?: "small" | "regular" | "wide" | "large";
  /** Escape, the backdrop or the close button: never `select` (a menu's) nor `navigate` (plugins/overlays.ts). */
  onClose: (reason: Exclude<CloseReason, "select" | "navigate">) => void;
  /** Drawn before the title, inside its heading (a decorative mark: give it aria-hidden). */
  mark?: JSX.Element;
  /** false: no close button; Escape still calls `onClose` (a dialog whose own buttons close it). */
  closable?: boolean;
  /** The body, then the action buttons. */
  children?: JSX.Element;
}

export function Dialog(props: DialogProps) {
  const [own, rest] = splitProps(props, ["open", "title", "size", "mark", "closable", "onClose", "children", "class"]);
  let dialog: HTMLDialogElement | undefined;
  let returnTo: Element | null = null;
  const titleId = `ui-dialog-${createUniqueId()}-title`;
  // Whether the press that ends in the next click began on the backdrop: a drag from inside the box
  // (a text selection, a slider) that is released on the backdrop clicks the dialog too, and must
  // not close it.
  let pressedOutside = false;
  // Closed by the caller's `open`, or by unmounting it while open: focus goes back either way.
  let endFocusWatch: (() => void) | undefined;
  const close = () => {
    endFocusWatch?.();
    if (!dialog?.open) return;
    dialog.close();
    if (returnTo instanceof HTMLElement && returnTo.isConnected) returnTo.focus();
    returnTo = null;
  };
  createEffect(
    on(() => own.open, (isOpen) => {
      if (!dialog) return;
      if (isOpen && !dialog.open) {
        returnTo = document.activeElement;
        const show = () => {
          if (!dialog?.isConnected || dialog.open || !own.open) return;
          dialog.showModal();
          // Not the ✕, the browser's choice: a field, else the safe button (dialogFocus.ts).
          endFocusWatch = firstFocus(dialog);
        };
        // A dialog drawn open is not on the page yet when this first runs.
        if (dialog.isConnected) show();
        else requestAnimationFrame(show);
      } else if (!isOpen) {
        close();
      }
    }),
  );
  onCleanup(close);
  return (
    <dialog
      {...rest}
      ref={(el) => { dialog = el; }}
      class={classes(cx(DIALOG, DIALOG_SIZE[own.size ?? "regular"]), own.class)}
      data-size={own.size ?? "regular"}
      aria-labelledby={titleId}
      data-overlay="dialog"
      onCancel={(e) => {
        e.preventDefault();
        own.onClose("escape");
      }}
      // The dialog box has no padding of its own: a press on the dialog itself is on its backdrop.
      // It closes only when both the press and the release were there.
      onPointerDown={(e) => { pressedOutside = e.target === e.currentTarget; }}
      onClick={(e) => {
        const outside = pressedOutside && e.target === e.currentTarget;
        pressedOutside = false;
        if (outside) own.onClose("outside");
      }}
    >
      {/* Both may shrink to the dialog's height: a body with a part that scrolls on its own keeps
          what follows it in view (EndDialog.tsx's fields); any other scrolls with the dialog. */}
      <div class="ui-dialog-in flex min-block-0 flex-col gap-4 p-5">
        <header class="ui-dialog-head flex items-center justify-between gap-3">
          {/* A long unbroken title wraps anywhere rather than widening the dialog. */}
          <h2 class="m-0 flex min-inline-0 items-center gap-2 text-lg [overflow-wrap:anywhere]" id={titleId}>{own.mark}<span class="min-inline-0">{own.title}</span></h2>
          <Show when={own.closable !== false}>
            <IconButton icon="x" label={lib("dialog.close")} data-action="close-dialog" onPress={() => { own.onClose("button"); }} />
          </Show>
        </header>
        {/* A view's trailing row of buttons alone is a footer: at the end, as DialogFooter's. */}
        <div class="ui-dialog-body flex min-block-0 flex-col gap-3 [&>.ui-row:last-child:not(:has(>:not(.ui-button)))]:justify-end">{own.children}</div>
      </div>
    </dialog>
  );
}

/**
 * A dialog's footer, the last of its body: its buttons at the end, Cancel first, then the main
 * action, all of one size; a spinner or a note may come before them.
 */
export function DialogFooter(props: { children: JSX.Element }) {
  return <div class="ui-dialog-foot flex flex-wrap items-center justify-end gap-2">{props.children}</div>;
}

/** How long the pointer rests on a target before its tooltip shows. */
export const TOOLTIP_DELAY_MS = 400;

/** Shown on hover (after a rest) or keyboard focus of `target`, and its accessible description. */
export function Tooltip(props: { target: HTMLElement | undefined; text: string; "data-node"?: string }) {
  const [shown, setShown] = createSignal(false);
  const [panel, setPanel] = createSignal<HTMLElement>();
  const tipId = `ui-tip-${createUniqueId()}`;
  createEffect(() => {
    const el = props.target;
    if (!el) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    // Hidden while the popover or menu the target opens is open, and after, until the pointer comes back.
    const gate = new TipGate(() => el.getAttribute("aria-expanded") === "true");
    const show = (ms: number) => {
      clearTimeout(timer);
      if (!gate.mayShow()) return;
      timer = setTimeout(() => { if (gate.mayShow()) setShown(true); }, ms);
    };
    const hide = () => {
      clearTimeout(timer);
      setShown(false);
    };
    const enter = () => {
      gate.pointerEntered();
      show(TOOLTIP_DELAY_MS);
    };
    // Keyboard focus shows it at once; a click's focus does not.
    const focus = () => { if (el.matches(":focus-visible, :has(:focus-visible)")) show(0); };
    const blur = () => {
      gate.focusLeft();
      hide();
    };
    const key = (e: KeyboardEvent) => { if (e.key === "Escape" && shown()) hide(); };
    const listeners: [string, EventListener][] = [
      ["pointerenter", enter],
      ["pointerleave", hide],
      ["pointerdown", hide],
      ["focusin", focus],
      ["focusout", blur],
      ["keydown", key as EventListener],
    ];
    for (const [name, fn] of listeners) el.addEventListener(name, fn);
    const watch = new MutationObserver(() => {
      if (el.getAttribute("aria-expanded") !== "true") return;
      gate.opened();
      hide();
    });
    watch.observe(el, { attributes: true, attributeFilter: ["aria-expanded"] });
    const before = el.getAttribute("aria-describedby");
    el.setAttribute("aria-describedby", before ? `${before} ${tipId}` : tipId);
    onCleanup(() => {
      watch.disconnect();
      for (const [name, fn] of listeners) el.removeEventListener(name, fn);
      if (before === null) el.removeAttribute("aria-describedby");
      else el.setAttribute("aria-describedby", before);
      hide();
    });
  });
  const pos = usePosition(shown, panel, () => boxOf(props.target), () => "top-start", 6);
  return (
    <>
      {/* What a screen reader reads as the target's description; the drawn tooltip is for the eye. */}
      <span id={tipId} hidden>{props.text}</span>
      <Show when={shown() && props.target}>
        <Portal mount={layerFor(props.target)}>
          <div
            ref={setPanel}
            class={TOOLTIP}
            aria-hidden="true"
            data-overlay="tooltip"
            data-node={props["data-node"]}
            style={{ left: `${pos()?.left ?? 0}px`, top: `${pos()?.top ?? 0}px`, opacity: pos() ? 1 : 0 }}
          >
            {props.text}
          </div>
        </Portal>
      </Show>
    </>
  );
}
