// `ui-button` and `ui-icon-button`, as the shell and plugin views draw them. Sizes: absent or
// `small` is the compact button, `large` the regular one. `tone` `primary` fills it; `danger` and
// `success` colour its border and text; `emphasis` `low` draws no fill until hovered, and
// at the small size sits tighter around its text. An icon button's `label` is its accessible name
// and tooltip. The looks are the tables below.

import { splitProps, type JSX } from "solid-js";
import type { Emphasis, Size, Tone } from "@papote/plugin";
import { autoFocusField } from "./autoFocus";
import { Icon } from "./Icon";
import { createHeldDisabled } from "./heldDisabled";
import { DISABLED, DISABLED_HELD, TOUCH } from "./look";
import { classes, cx, toneAttr, type Native } from "./native";
import { pressRefused } from "./trustedPress";

const BUTTON = cx(
  "ui-button inline-flex items-center rounded-sm border font-medium whitespace-nowrap [&_.ui-icon]:inline-[1rem] [&_.ui-icon]:block-[1rem]",
  DISABLED,
  DISABLED_HELD,
  TOUCH,
);

const BUTTON_SIZE: Record<Size, string> = {
  small: "gap-2 px-[0.65rem] py-1 text-xs",
  large: "gap-2 px-[0.9rem] py-[0.45rem] text-sm",
};

/**
 * A small low-emphasis button draws no border nor fill until hovered, so it needs less room around
 * its text: tighter padding and icon gap (a bar's quick Pull and Push counts).
 */
const SMALL_LOW = "gap-1 px-[0.4rem] py-1 text-xs";

/** The size classes, tighter for a small low-emphasis button. */
function sizeClass(size: Size, emphasis: Emphasis | undefined): string {
  return size === "small" && emphasis === "low" ? SMALL_LOW : BUTTON_SIZE[size];
}

/** Border, fill and text, by emphasis then tone. `warning` has no look of its own yet. */
const BUTTON_LOOK: Record<"normal" | "low", Record<Tone, string>> = {
  normal: {
    neutral: "border-border-strong bg-surface hover:border-accent",
    primary: "border-accent bg-accent text-on-accent hover:border-accent-hover hover:bg-accent-hover",
    success: "border-ok-border bg-surface text-ok-text",
    warning: "border-border-strong bg-surface hover:border-accent",
    danger: "border-bad-border bg-surface text-bad-text",
  },
  low: {
    neutral: "border-transparent bg-transparent hover:bg-surface-2",
    primary: "border-transparent bg-transparent text-accent-text hover:bg-surface-2",
    success: "border-ok-border bg-transparent text-ok-text hover:bg-surface-2",
    warning: "border-transparent bg-transparent hover:bg-surface-2",
    danger: "border-bad-border bg-transparent text-bad-text hover:bg-surface-2",
  },
};

const ICON_BUTTON = cx(
  "ui-icon-button relative inline-grid flex-none place-items-center rounded-sm border border-transparent bg-transparent text-[1rem] hover:bg-surface-2",
  // A toggle that is on (a log's Follow): pressed, ringed.
  "aria-pressed:border-border-strong aria-pressed:bg-surface-2",
  "[&_.ui-icon]:inline-[1rem] [&_.ui-icon]:block-[1rem]",
  DISABLED,
  DISABLED_HELD,
  TOUCH,
);

/** Absent is the medium one, 44 px square on a phone. */
const ICON_BUTTON_SIZE: Record<Size | "medium", string> = {
  small: "inline-[1.6rem] block-[1.6rem]",
  medium: "inline-[2rem] block-[2rem] max-regular:inline-[44px] max-regular:block-[44px]",
  large: "inline-[2.4rem] block-[2.4rem]",
};

const ICON_BUTTON_TONE: Record<Tone, string> = { neutral: "", primary: "text-accent-text", success: "", warning: "", danger: "text-bad-text" };

/**
 * A small button's class list, for a button drawn outside Solid (a CodeMirror widget's), so it
 * looks as `Button` does.
 */
export function buttonClass(tone: Tone = "neutral", emphasis?: Emphasis): string {
  return cx(BUTTON, sizeClass("small", emphasis), BUTTON_LOOK[emphasis === "low" ? "low" : "normal"][tone]);
}

type ButtonNative = Native<HTMLButtonElement, JSX.ButtonHTMLAttributes<HTMLButtonElement>>;

export interface ButtonProps extends ButtonNative {
  tone?: Tone;
  size?: Size;
  emphasis?: Emphasis;
  /** A Lucide name, drawn before the text. */
  icon?: string;
  disabled?: boolean;
  /** The accessible name, when the text does not say it (an icon only). */
  label?: string;
  /** `submit` in a form; `button` otherwise. */
  type?: "button" | "submit";
  onPress?: (e: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
  children?: JSX.Element;
}

export function Button(props: ButtonProps) {
  const [own, rest] = splitProps(props, ["tone", "size", "emphasis", "icon", "disabled", "label", "type", "onPress", "children", "class", "ref"]);
  const hold = createHeldDisabled(() => own.disabled ?? false);
  // The element itself, which a press must be aimed at to count (trustedPress.ts).
  let buttonEl: HTMLButtonElement | undefined;
  const tone = () => toneAttr(own.tone);
  const size = (): Size => own.size ?? "small";
  return (
    <button
      {...rest}
      type={own.type ?? "button"}
      class={classes(cx(BUTTON, sizeClass(size(), own.emphasis), BUTTON_LOOK[own.emphasis === "low" ? "low" : "normal"][tone()]), own.class)}
      data-tone={tone()}
      data-size={size()}
      aria-label={own.label || rest["aria-label"]}
      ref={(el) => { buttonEl = el; hold.track(el); refTo(own.ref, el); }}
      disabled={hold.native()}
      aria-disabled={hold.aria()}
      onClick={(e) => { if (hold.blocked() || pressRefused(e, buttonEl)) e.preventDefault(); else own.onPress?.(e); }}
    >
      <Icon name={own.icon ?? null} />
      {own.children}
    </button>
  );
}

type AnchorNative = Native<HTMLAnchorElement, JSX.AnchorHTMLAttributes<HTMLAnchorElement>>;

export interface ButtonLinkProps extends AnchorNative {
  href: string;
  tone?: Tone;
  size?: Size;
  emphasis?: Emphasis;
  /** A click on it: an in-app route follows it in place (`followLink`). */
  onPress?: (e: MouseEvent & { currentTarget: HTMLAnchorElement }) => void;
  children?: JSX.Element;
}

/** A link that leads somewhere, drawn as a button (Open, View, Back to the Marketplace). */
export function ButtonLink(props: ButtonLinkProps) {
  const [own, rest] = splitProps(props, ["href", "tone", "size", "emphasis", "onPress", "children", "class"]);
  const tone = () => toneAttr(own.tone);
  const size = (): Size => own.size ?? "small";
  return (
    <a
      {...rest}
      href={own.href}
      class={classes(cx(BUTTON, LINK_TEXT[tone()], sizeClass(size(), own.emphasis), BUTTON_LOOK[own.emphasis === "low" ? "low" : "normal"][tone()]), own.class)}
      data-tone={tone()}
      data-size={size()}
      onClick={(e) => own.onPress?.(e)}
    >
      {own.children}
    </a>
  );
}

/** A link's own colour and underline off, where the button's look gives no text colour. */
const LINK_TEXT: Record<Tone, string> = {
  neutral: "text-text no-underline",
  primary: "no-underline",
  success: "no-underline",
  warning: "text-text no-underline",
  danger: "no-underline",
};

export interface IconButtonProps extends ButtonNative {
  /** A Lucide name. */
  icon: string;
  /** The accessible name and the tooltip: required. */
  label: string;
  tone?: Tone;
  size?: Size;
  disabled?: boolean;
  type?: "button" | "submit";
  /** Focused once shown (autoFocus.ts); a plugin view's button gives `focusRoot`, so it follows focusGate.ts. */
  autoFocus?: boolean;
  focusRoot?: () => Element | undefined;
  onPress?: (e: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
}

/**
 * An icon button's look, for an element that only looks like one: a row's pointer-only toggle
 * inside an option, which may hold no control (its keyboard way is the row's own key).
 */
export function iconButtonLook(size: Size | "medium" = "medium"): string {
  return cx(ICON_BUTTON, ICON_BUTTON_SIZE[size]);
}

export function IconButton(props: IconButtonProps) {
  const [own, rest] = splitProps(props, ["icon", "label", "tone", "size", "disabled", "type", "onPress", "class", "title", "ref", "autoFocus", "focusRoot"]);
  const hold = createHeldDisabled(() => own.disabled ?? false);
  let buttonEl: HTMLButtonElement | undefined;
  return (
    <button
      {...rest}
      type={own.type ?? "button"}
      class={classes(cx(ICON_BUTTON, ICON_BUTTON_SIZE[own.size ?? "medium"], ICON_BUTTON_TONE[toneAttr(own.tone)]), own.class)}
      data-tone={toneAttr(own.tone)}
      data-size={own.size}
      aria-label={own.label}
      title={own.title ?? own.label}
      ref={(el) => {
        buttonEl = el;
        hold.track(el);
        refTo(own.ref, el);
        if (own.autoFocus === true) autoFocusField(el, own.focusRoot);
      }}
      disabled={hold.native()}
      aria-disabled={hold.aria()}
      onClick={(e) => { if (hold.blocked() || pressRefused(e, buttonEl)) e.preventDefault(); else own.onPress?.(e); }}
    >
      <Icon name={own.icon} />
    </button>
  );
}

/** Hands the element to the caller's `ref`: Solid compiles `ref={x}` and `ref={fn}` to a function. */
export function refTo(ref: unknown, el: HTMLButtonElement): void {
  if (typeof ref === "function") (ref as (el: HTMLButtonElement) => void)(el);
}
