// The automation form of a Note (wiki: Automated notes › The panel), drawn in the panel as Edit
// text is: Title, Prompt, Agent (the shell's agent chip), Trigger (a select, with the hours or the
// time of the periodic ones), the line saying where it runs, and Make it a manual note (on a note
// already automated), Cancel and Save. Save checks the draft here: what is wrong is said under each
// field wrong (several at once), and goes as soon as that field is edited. Its caller checks the
// size, saves and approves; a refusal of theirs is a toast (views/failures.ts). Each change is
// handed to `changed`, and the form can open on a draft left open (`start`): views/drafts.ts.

import { LiveProp, agentChipValueOf, el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { MAX_HOURS, MAX_PROMPT, characters, draftOf, draftProblems, type Automation, type Draft, type DraftField, type Problem } from "./automation.ts";
import type { Words } from "./strings.ts";

/** What the form's buttons do; `save` and `manual` end once done (the form is then gone) or refused (told in a toast; the form stays). */
export interface FormActions {
  save(draft: Draft): Promise<void>;
  cancel(): void;
  /** Make it a manual note; `null` on a note that is not automated yet. */
  manual: (() => Promise<void>) | null;
  /** What the fields open with (a draft left open); the title's and the automation's by default. */
  start?: Draft;
  /** The person changed a field: what the form holds now, to keep as a draft. */
  changed?: (draft: Draft) => void;
  /** The `keep` of the prompt's field (its dragged height): unique in the view. */
  keep?: string;
}

const KINDS = ["manual", "every", "start", "daily"] as const;

/** Sets or clears (`null`) the words under one field; the records, none when they are already so. */
type SayError = (error: string | null) => MutationRecord[];

export function automationForm(w: Words, title: string, automation: Automation | null, act: FormActions): ElementNode {
  const draft = act.start ? { ...act.start, chip: { ...act.start.chip } } : draftOf(title, automation);
  const changed = (): void => act.changed?.({ ...draft });
  let busy = false;
  /** One act at a time. */
  const run = async (what: () => Promise<void>) => {
    if (busy) return;
    busy = true;
    await what();
    busy = false;
  };
  /** The fields that can be wrong, while shown: the prompt, and the trigger's hours or time. */
  const fields: Partial<Record<DraftField, SayError>> = {};
  const words = (p: Problem) => w.t(p.key, Object.fromEntries(Object.entries(p.vars ?? {}).map(([k, v]) => [k, typeof v === "number" ? w.count(v) : v])));
  const save = () => {
    const problems = draftProblems(draft);
    const wrong = Object.entries(problems) as [DraftField, Problem][];
    if (wrong.length === 0) return run(() => act.save(draft));
    const out = wrong.flatMap(([field, p]) => fields[field]?.(words(p)) ?? []);
    if (out.length > 0) send(...out);
    return Promise.resolve();
  };
  /** The person edited `field`: what was said wrong of it goes, and the draft is kept. */
  const edited = (field: DraftField): MutationRecord[] => {
    changed();
    return fields[field]?.(null) ?? [];
  };
  const clear = (field: DraftField): void => {
    const out = edited(field);
    if (out.length > 0) send(...out);
  };
  const count = () => w.t("promptCount", { count: w.count(characters(draft.prompt)), max: w.count(MAX_PROMPT) });
  const prompt: ElementNode<"ui-text-area"> = el("ui-text-area", { label: w.t("promptField"), value: draft.prompt, rows: 5, hint: count(), ...(act.keep ? { keep: act.keep } : {}) }, [], {
    input: (p) => {
      draft.prompt = p.value;
      send(setProp(prompt, "hint", count()), ...edited("prompt"));
    },
    submit: () => void save(),
  });
  const promptError = new LiveProp(prompt, "error");
  fields.prompt = (e) => promptError.set(e);
  /** The field a periodic trigger adds beside the select: the hours, or the time of day. */
  const detail = (): ElementNode | null => {
    delete fields.hours;
    delete fields.time;
    if (draft.kind === "every") {
      const hours = el("ui-number-field", { label: w.t("hoursField"), value: draft.hours, min: 1, max: MAX_HOURS, step: 1 }, [], {
        change: (p) => {
          draft.hours = p.value;
          clear("hours");
        },
      });
      const error = new LiveProp(hours, "error");
      fields.hours = (e) => error.set(e);
      return hours;
    }
    if (draft.kind !== "daily") return null;
    const time = el("ui-text-field", { label: w.t("timeField"), value: draft.at, placeholder: "07:30", maxLength: 5 }, [], {
      input: (p) => {
        draft.at = p.value;
        clear("time");
      },
    });
    const error = new LiveProp(time, "error");
    fields.time = (e) => error.set(e);
    return time;
  };
  const first = detail();
  let detailed = first !== null;
  const options = [
    { value: "manual", label: w.t("triggerManual") },
    { value: "every", label: w.t("triggerEvery") },
    { value: "daily", label: w.t("triggerDaily") },
    { value: "start", label: w.t("triggerStart") },
  ];
  const trigger: ElementNode<"ui-row"> = el("ui-row", { gap: 2, align: "end", wrap: true }, [
    el("ui-select", { label: w.t("triggerField"), value: draft.kind, options }, [], {
      change: (p) => {
        const kind = KINDS.find((k) => k === p.value);
        if (kind === undefined || kind === draft.kind) return;
        draft.kind = kind;
        changed();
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
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("formIntro")]),
    el("ui-text-field", { label: w.t("titleField"), value: draft.title, autoFocus: true }, [], { input: (p) => { draft.title = p.value; changed(); } }),
    prompt,
    el("ui-agent-chip", { value: draft.chip, label: w.t("agentField") }, [], {
      change: (p) => {
        const value = agentChipValueOf(p.value);
        if (value) draft.chip = value;
        changed();
      },
    }),
    trigger,
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("automationLocal")]),
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("noteSecret")]),
    // The end of the form, at the end of its line whatever wraps: Cancel, then the main action.
    el("ui-row", { gap: 2, justify: "end", align: "center", wrap: true }, [
      ...(manual ? [el("ui-button", { emphasis: "low" }, [w.t("makeManual")], { press: () => void run(manual) })] : []),
      el("ui-button", {}, [w.t("cancel")], { press: () => act.cancel() }),
      el("ui-button", { tone: "primary" }, [w.t("save")], { press: () => void save() }),
    ]),
  ]);
}
