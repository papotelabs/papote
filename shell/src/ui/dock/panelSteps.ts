// The narrow agent chip panel's steps (mockup: pame/Proposal 6, drawing 3): it opens on the summary
// (a); its Agent row opens b, Provider c, Model d. Arriving on a step puts focus on its back arrow,
// so Enter or Escape returns without a pick; back on the summary, focus is on the row that opened
// the step. Escape goes back one step, then closes the panel (AgentChip.tsx).

import { createSignal, type Accessor } from "solid-js";

export type Step = "summary" | "agent" | "provider" | "model";
export type ListStep = Exclude<Step, "summary">;

export interface PanelSteps {
  step: Accessor<Step>;
  /** The element the steps are drawn in, where focus is looked for. */
  setRoot: (el: HTMLElement) => void;
  /** Opens a list's step, focus on its back arrow. */
  open: (step: ListStep) => void;
  /** Back to the summary, focus on the row that opened the step; false on the summary already. */
  back: () => boolean;
  /** Back to the summary without moving focus (the panel opens again). */
  reset: () => void;
}

export function createPanelSteps(): PanelSteps {
  const [step, setStep] = createSignal<Step>("summary");
  let root: HTMLElement | undefined;
  const focus = (selector: string) => {
    // Once the step is drawn: a microtask runs after Solid's synchronous update.
    queueMicrotask(() => { root?.querySelector<HTMLElement>(selector)?.focus(); });
  };
  return {
    step,
    setRoot: (el) => { root = el; },
    open: (next) => {
      setStep(next);
      focus("[data-pp-back]");
    },
    back: () => {
      const from = step();
      if (from === "summary") return false;
      setStep("summary");
      focus(`[data-pp-open="${from}"]`);
      return true;
    },
    reset: () => { setStep("summary"); },
  };
}
