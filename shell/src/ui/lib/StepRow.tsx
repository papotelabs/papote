// A row that opens the next step of a panel, as a phone's settings list does: its name, what is
// chosen (with an icon before it), an optional muted note, and a chevron. Rows set one under the
// other are ruled apart. The agent chip's narrow panel uses it for Agent, Provider and Model
// (ui/dock/AgentPanelSummary.tsx). Its accessible name is `label`, which says the value and the act.

import { Show, splitProps, type JSX } from "solid-js";
import { FOCUS_INSET, TOUCH } from "./look";
import { classes, cx, type Native } from "./native";

const ROW = cx(
  "flex block-[2.5rem] flex-none items-center gap-2 border-0 bg-transparent px-[calc(var(--space-2)+1px)] text-start text-sm text-text",
  "[&+&]:shadow-[0_-1px_0_var(--border)]",
  "cursor-pointer hover:bg-surface-2 disabled:cursor-default disabled:opacity-60",
  FOCUS_INSET,
  TOUCH,
);
const KEY = "inline-[4.125rem] flex-none text-xs font-bold text-muted";
const VALUE = "flex min-inline-0 flex-1 items-center gap-2";
const TEXT = "min-inline-0 truncate";
const NOTE = "min-inline-0 max-inline-[45%] flex-none truncate text-xs text-muted";
const CHEVRON = "flex-none text-muted";

export interface StepRowProps extends Native<HTMLButtonElement, JSX.ButtonHTMLAttributes<HTMLButtonElement>> {
  /** The row's name, drawn first ("Provider"). */
  name: string;
  /** What is chosen. */
  value: string;
  /** Drawn before the value (an avatar, a dot). */
  lead?: JSX.Element;
  note?: string;
  /** The accessible name ("Provider: Anthropic. Change"). */
  label: string;
  disabled?: boolean;
  onPress: () => void;
}

export function StepRow(props: StepRowProps) {
  const [own, rest] = splitProps(props, ["name", "value", "lead", "note", "label", "disabled", "onPress", "class"]);
  return (
    <button
      {...rest}
      type="button"
      class={classes(ROW, own.class)}
      aria-label={own.label}
      disabled={own.disabled}
      onClick={() => { own.onPress(); }}
    >
      <span class={KEY} aria-hidden="true">{own.name}</span>
      <span class={VALUE} aria-hidden="true">{own.lead}<span class={TEXT}>{own.value}</span></span>
      <Show when={own.note}>{(n) => <span class={NOTE} aria-hidden="true">{n()}</span>}</Show>
      <span class={CHEVRON} aria-hidden="true">›</span>
    </button>
  );
}
