// The event form's parts that come and go: a `slot` (a stack whose content is built again from the
// draft when it should change, so what was typed comes back), and the repeat fields: how often
// (none, daily, weekly, monthly, yearly), every how many, and when it stops (never, on a day, after
// a number of times). Each field writes into the draft; the form checks it (model.ts) on save and
// tells what is wrong under the field (fieldErrors.ts).

import { el, insert, remove, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { FieldErrors } from "./fieldErrors.ts";
import { EVERY, MAX_COUNT, MAX_INTERVAL, type Draft, type Ends } from "./model.ts";
import { EVERY_KEY, UNIT_KEY, type Strings } from "./strings.ts";

/** A stack showing what `build` answers (nothing for null); `redraw` builds it again. */
export interface Slot {
  node: ElementNode<"ui-stack">;
  redraw(): void;
}

export function slot(build: () => ElementNode | null, gap: 1 | 2 | 3 = 3): Slot {
  const first = build();
  let shown = first !== null;
  const node = el("ui-stack", { gap }, first ? [first] : []);
  return {
    node,
    redraw: () => {
      const next = build();
      send(...(shown ? [remove(node, 0)] : []), ...(next ? [insert(node, 0, next)] : []));
      shown = next !== null;
    },
  };
}

const isEnds = (v: string): v is Ends => v === "never" || v === "until" || v === "count";

/** The repeat fields of a form, and what to call when the event's first day changes. */
export interface RepeatFields {
  node: ElementNode<"ui-stack">;
  /** The draft's `date` changed: the last day's field, if shown, may not be before it. */
  firstDayChanged(): void;
}

/** How it repeats: the rule, and, when it repeats, its interval and its end; each field's error is in `errors`; `changed` hears each edit. */
export function repeatFields(s: Strings, draft: Draft, errors: FieldErrors, changed: () => void = () => {}): RepeatFields {
  const unit = () => (draft.every === "" ? "" : s.plural(UNIT_KEY[draft.every], draft.interval ?? 1));
  /** The last day's field while it is shown: its `min` follows the first day. */
  let until: ElementNode<"ui-date-field"> | null = null;
  const endOf = () => {
    until = null;
    errors.gone(...(["until", "count"] as const).filter((f) => f !== draft.ends));
    if (draft.ends === "until") {
      until = el("ui-date-field", { label: s.t("fieldUntil"), value: draft.until, ...(draft.date ? { min: draft.date } : {}), ...errors.props("until") }, [], {
        change: ({ value }) => {
          draft.until = value;
          errors.set("until", undefined);
          changed();
        },
      });
      return errors.shown("until", until);
    }
    if (draft.ends === "count") {
      return errors.shown("count", el("ui-number-field", { label: s.t("fieldCount"), value: draft.count, min: 1, max: MAX_COUNT, step: 1, ...errors.props("count") }, [], {
        change: ({ value }) => {
          draft.count = value;
          errors.set("count", undefined);
          changed();
        },
      }));
    }
    return null;
  };
  const details = slot(() => {
    // The end's field goes with the details: built again below when it still repeats.
    until = null;
    if (draft.every === "") {
      errors.gone("interval", "until", "count");
      return null;
    }
    // Built with the details, so a node is never inserted twice.
    const endField = slot(endOf, 1);
    const interval: ElementNode<"ui-number-field"> = errors.shown("interval", el(
      "ui-number-field",
      { label: s.t("fieldInterval"), value: draft.interval, min: 1, max: MAX_INTERVAL, step: 1, unit: unit(), ...errors.props("interval") },
      [],
      {
        change: ({ value }) => {
          draft.interval = value;
          errors.set("interval", undefined);
          send(setProp(interval, "unit", unit()));
          changed();
        },
      },
    ));
    const ends = el(
      "ui-select",
      {
        label: s.t("fieldEnds"),
        value: draft.ends,
        options: [
          { value: "never", label: s.t("endsNever") },
          { value: "until", label: s.t("endsUntil") },
          { value: "count", label: s.t("endsCount") },
        ],
      },
      [],
      {
        change: ({ value }) => {
          if (!isEnds(value) || value === draft.ends) return;
          draft.ends = value;
          endField.redraw();
          changed();
        },
      },
    );
    const parts: ElementNode[] = [el("ui-row", { gap: 2, wrap: true, align: "end" }, [interval, ends]), endField.node];
    if (draft.every === "monthly") parts.push(el("ui-text", { size: "small", emphasis: "low" }, [s.t("fieldMonthlyHint")]));
    return el("ui-stack", { gap: 2 }, parts);
  });
  const options = [{ value: "", label: s.t("repeatNone") }, ...EVERY.map((every) => ({ value: every, label: s.plural(EVERY_KEY[every], 1) }))];
  const rule = el("ui-select", { label: s.t("fieldRepeat"), value: draft.every, options }, [], {
    change: ({ value }) => {
      const every = value === "" ? "" : EVERY.find((e) => e === value);
      if (every === undefined || every === draft.every) return;
      draft.every = every;
      details.redraw();
      changed();
    },
  });
  return {
    node: el("ui-stack", { gap: 2 }, [rule, details.node]),
    firstDayChanged: () => {
      if (until) send(setProp(until, "min", draft.date || null));
    },
  };
}
