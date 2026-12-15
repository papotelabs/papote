// The automation form of a Note (wiki: Automated notes › The panel), drawn in the panel as Edit
// text is: Title, Prompt, Agent (the shell's agent chip), Trigger (a select, with the hours or the
// time of the periodic ones), the line saying where it runs, and Make it a manual note (on a note
// already automated), Cancel and Save. Save checks the draft here; its caller checks the size, saves
// and approves.

import { agentChipValueOf, el, insert, remove, send, setProp, setText, text, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { MAX_HOURS, MAX_PROMPT, characters, draftOf, draftProblem, type Automation, type Draft } from "./automation.ts";
import type { Words } from "./strings.ts";

/** What the form's buttons do; `save` and `manual` answer why not, or `null` once done (the form is then gone). */
export interface FormActions {
  save(draft: Draft): Promise<string | null>;
  cancel(): void;
  /** Make it a manual note; `null` on a note that is not automated yet. */
  manual: (() => Promise<string | null>) | null;
}

const KINDS = ["manual", "every", "start", "daily"] as const;

export function automationForm(w: Words, title: string, automation: Automation | null, act: FormActions): ElementNode {
  const draft = draftOf(title, automation);
  const error = text("");
  let busy = false;
  /** One act at a time; a refusal is said under the fields, which are still there. */
  const run = async (what: () => Promise<string | null>) => {
    if (busy) return;
    busy = true;
    const why = await what();
    busy = false;
    if (why !== null) send(setText(error, why));
  };
  const save = () => {
    const problem = draftProblem(draft);
    if (problem === null) return run(() => act.save(draft));
    const vars = Object.fromEntries(Object.entries(problem.vars ?? {}).map(([k, v]) => [k, typeof v === "number" ? w.count(v) : v]));
    send(setText(error, w.t(problem.key, vars)));
    return Promise.resolve();
  };
  const count = () => w.t("promptCount", { count: w.count(characters(draft.prompt)), max: w.count(MAX_PROMPT) });
  const prompt: ElementNode<"ui-text-area"> = el("ui-text-area", { label: w.t("promptField"), value: draft.prompt, rows: 5, hint: count() }, [], {
    input: (p) => {
      draft.prompt = p.value;
      send(setProp(prompt, "hint", count()));
    },
    submit: () => void save(),
  });
  /** The field a periodic trigger adds beside the select: the hours, or the time of day. */
  const detail = (): ElementNode | null => {
    if (draft.kind === "every") {
      return el("ui-number-field", { label: w.t("hoursField"), value: draft.hours, min: 1, max: MAX_HOURS, step: 1 }, [], { change: (p) => { draft.hours = p.value; } });
    }
    if (draft.kind !== "daily") return null;
    return el("ui-text-field", { label: w.t("timeField"), value: draft.at, placeholder: "07:30", maxLength: 5 }, [], { input: (p) => { draft.at = p.value; } });
  };
  const first = detail();
  let detailed = first !== null;
  const options = [
    { value: "manual", label: w.t("triggerManual") },
    { value: "every", label: w.t("triggerEvery") },
    { value: "start", label: w.t("triggerStart") },
    { value: "daily", label: w.t("triggerDaily") },
  ];
  const trigger: ElementNode<"ui-row"> = el("ui-row", { gap: 2, align: "end", wrap: true }, [
    el("ui-select", { label: w.t("triggerField"), value: draft.kind, options }, [], {
      change: (p) => {
        const kind = KINDS.find((k) => k === p.value);
        if (kind === undefined || kind === draft.kind) return;
        draft.kind = kind;
        const out: MutationRecord[] = detailed ? [remove(trigger, 1)] : [];
        const next = detail();
        detailed = next !== null;
        if (next) out.push(insert(trigger, 1, next));
        if (out.length > 0) send(...out);
      },
    }),
    ...(first ? [first] : []),
  ]);
  const manual = act.manual;
  return el("ui-stack", { gap: 2 }, [
    el("ui-text-field", { label: w.t("titleField"), value: draft.title }, [], { input: (p) => { draft.title = p.value; } }),
    prompt,
    el("ui-agent-chip", { value: draft.chip, label: w.t("agentField") }, [], {
      change: (p) => {
        const value = agentChipValueOf(p.value);
        if (value) draft.chip = value;
      },
    }),
    trigger,
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("automationLocal")]),
    el("ui-text", { tone: "danger" }, [error]),
    el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [
      el("ui-row", {}, manual ? [el("ui-button", { emphasis: "low" }, [w.t("makeManual")], { press: () => void run(manual) })] : []),
      el("ui-row", { gap: 2 }, [
        el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: () => act.cancel() }),
        el("ui-button", { tone: "primary" }, [w.t("save")], { press: () => void save() }),
      ]),
    ]),
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("noteSecret")]),
  ]);
}
