// The Calendar tab's two dialogs: the event form (add or edit: title, day, all day or start and
// end times, note, how it repeats) and the delete confirmation. A day of a repeating event is
// edited or deleted alone (the backend skips that day; an edit makes it an event of its own) or
// with all its repeats. Each dialog is inserted into the tab's dialog host when it opens and
// removed when it closes, so the page under it is never drawn again for it. The form checks the
// draft as the backend will (model.ts): what is wrong is told under each wrong field, all at once,
// and a field's error goes when it is edited (fieldErrors.ts); a title or a note too long says so
// as it is typed. A save the backend refuses is the dialog's own `error`, with the caught error as
// its `cause`; the form stays open with what was typed. A delete that fails is told in a toast
// (failures.ts). A saved change comes back to the tab as `changed`. The form left open is kept with
// what was typed (kept.ts), and the tab opens it again when it starts; saved or closed, it is not.

import { call, el, insert, reason, remove, send, setProp, tellWrite, type ElementNode } from "@papote/plugin/view";
import type { Day } from "./dates.ts";
import { FieldErrors } from "./fieldErrors.ts";
import { TOAST } from "./failures.ts";
import { kept, type FormStart, type Scope } from "./kept.ts";
import { checkDraft, draftOf, emptyDraft, MAX_NOTE, MAX_TITLE, tooLong, type CalendarEvent, type Draft, type Field, type Problem } from "./model.ts";
import { repeatFields, slot } from "./repeatForm.ts";
import type { Strings } from "./strings.ts";

/** Where the dialogs go: a node of the page that holds nothing else. */
export type DialogHost = ElementNode<"ui-stack">;

type Dialog = ElementNode<"ui-form-dialog"> | ElementNode<"ui-confirm">;

/** The dialog shown and its host; a late answer for one already closed or replaced writes nothing. */
let shown: { host: DialogHost; node: Dialog } | null = null;

/** Removes the dialog shown, if any: a form closed, saved or replaced leaves no draft kept. */
export function closeDialog(): void {
  const s = shown;
  shown = null;
  if (!s) return;
  send(remove(s.host, 0));
  kept().form.clear();
}

/** Forgets the dialog without removing it: its host was removed with the page. Its draft stays kept, for the page drawn next. */
export function forgetDialog(): void {
  shown = null;
}

/** Whether a dialog is shown. */
export function dialogShown(): boolean {
  return shown !== null;
}

function show(host: DialogHost, node: Dialog): void {
  closeDialog();
  shown = { host, node };
  send(insert(host, 0, node));
}

function dialogIs(node: Dialog): boolean {
  return shown?.node === node;
}

/** The most characters of an event's title in the delete dialog's head. */
const SHORT_TITLE = 60;

/**
 * Opens the form: `event` to edit, or a new event on `day`. A day of a repeating event is changed
 * alone or with all its repeats. `start`: the form as it was left (kept.ts), shown again with what
 * was typed; each change is kept until the form is saved or closed.
 */
export function openForm(s: Strings, host: DialogHost, day: Day, event?: CalendarEvent, start?: FormStart): void {
  const draft: Draft = start ? { ...start.draft } : event ? draftOf(event) : emptyDraft(day);
  const repeating = event?.repeat !== undefined;
  // The day shown follows the scope: the day picked for "only this day", the first day for all.
  let scope: Scope = repeating ? (start?.scope ?? "one") : "all";
  const dates: Record<Scope, string> = start ? { ...start.dates } : { one: event?.date ?? day, all: draft.date };
  draft.date = dates[scope];
  let busy = false;
  const errors = new FieldErrors();
  /** What is typed is kept (300 ms later) until the form is saved or closed. */
  const changed = () => {
    if (!dialogIs(dialog)) return;
    const which = event ? { id: event.id, date: event.date } : null;
    kept().form.set({ event: which, day, scope, dates: { ...dates, [scope]: draft.date }, draft: { ...draft } });
  };
  /** A field was edited: its error goes, and the form is kept. */
  const edited = (field: Field) => {
    errors.set(field, undefined);
    changed();
  };
  // The times show only when the event is not all day: built again from the draft each time, so
  // what was picked comes back. Their hint is one line under both, so the two fields stay in line.
  const times = slot(() => {
    if (draft.allDay) {
      errors.gone("start", "end");
      return null;
    }
    const time = (field: "start" | "end", label: string) => errors.shown(field, el("ui-time-field", { label, value: draft[field], ...errors.props(field) }, [], {
      change: ({ value }) => {
        draft[field] = value;
        edited(field);
      },
    }));
    return el("ui-stack", { gap: 1 }, [
      el("ui-row", { gap: 2, wrap: true, align: "start" }, [time("start", s.t("fieldStart")), time("end", s.t("fieldEnd"))]),
      el("ui-text", { size: "small", emphasis: "low" }, [s.t("fieldTimeHint")]),
    ]);
  }, 1);
  /** A title or a note says it is too long as it is typed, and stops saying so once it fits. */
  const typed = (field: "title" | "note", max: number, problem: Problem) => ({ value }: { value: string }) => {
    draft[field] = value;
    errors.set(field, tooLong(value, max) ? s.problem(problem) : undefined);
    changed();
  };
  const allDay = el("ui-checkbox", { label: s.t("fieldAllDay"), checked: draft.allDay }, [], {
    change: ({ checked }) => {
      if (checked === draft.allDay) return;
      draft.allDay = checked;
      times.redraw();
      changed();
    },
  });
  // The day, and how it repeats unless only one day of a repeating event is changed.
  const when = slot(() => {
    const repeat = scope === "all" ? repeatFields(s, draft, errors, changed) : null;
    if (!repeat) errors.gone("interval", "until", "count");
    const label = s.t(repeating && scope === "all" ? "fieldFirstDate" : "fieldDate");
    return el("ui-stack", { gap: 3 }, [
      errors.shown("date", el("ui-date-field", { label, value: draft.date, ...errors.props("date") }, [], {
        change: ({ value }) => {
          draft.date = value;
          edited("date");
          repeat?.firstDayChanged();
        },
      })),
      ...(repeat ? [repeat.node] : []),
    ]);
  });
  // Built only for the dialog that shows it: a node never inserted would keep its handler for good.
  const scopeSwitch = () => el("ui-segmented", {
    label: s.t("scope"), value: scope, options: [{ value: "one", label: s.t("scopeOne") }, { value: "all", label: s.t("scopeAll") }],
  }, [], {
    change: ({ value }) => {
      if ((value !== "one" && value !== "all") || value === scope) return;
      dates[scope] = draft.date;
      scope = value;
      draft.date = dates[scope];
      when.redraw();
      changed();
    },
  });
  const dialog: ElementNode<"ui-form-dialog"> = el(
    "ui-form-dialog",
    { open: true, title: s.t(event ? "formEdit" : "formAdd"), submitLabel: s.t(event ? "formSave" : "add"), cancelLabel: s.t("formCancel") },
    [
      el("ui-stack", { gap: 3 }, [
        ...(repeating ? [scopeSwitch()] : []),
        errors.shown("title", el("ui-text-field", { label: s.t("fieldTitle"), value: draft.title, autoFocus: true }, [], {
          input: typed("title", MAX_TITLE, { key: "titleLong", max: MAX_TITLE }),
        })),
        when.node,
        allDay,
        times.node,
        errors.shown("note", el("ui-text-area", { label: s.t("fieldNote"), value: draft.note, rows: 3, keep: "event.note" }, [], {
          input: typed("note", MAX_NOTE, { key: "noteLong", max: MAX_NOTE }),
        })),
      ]),
    ],
    {
      submit: async () => {
        if (busy) return;
        const checked = checkDraft(draft, scope === "all");
        const problems = "problems" in checked ? checked.problems : {};
        errors.setAll(Object.fromEntries(Object.entries(problems).map(([f, p]) => [f, s.problem(p)])));
        if (!("fields" in checked)) return;
        busy = true;
        send(setProp(dialog, "busy", true), setProp(dialog, "error", null), setProp(dialog, "cause", null));
        const which = event && scope === "one" ? { id: event.id, occurrence: event.date } : event ? { id: event.id } : {};
        const title = draft.title.trim();
        const telling = tellWrite(TOAST.save, s.t("saving", { title }));
        try {
          await call(event ? "update" : "add", { ...which, ...checked.fields });
          telling.done(s.t("saved", { title }));
          if (dialogIs(dialog)) closeDialog();
        } catch (error) {
          // Told in the dialog; a "Saving…" toast already shown says it was not saved.
          telling.done(s.t("notSaved", { title }));
          const why = reason(error);
          if (dialogIs(dialog)) send(setProp(dialog, "busy", null), setProp(dialog, "error", s.t("saveFailed", { reason: why })), setProp(dialog, "cause", why));
        } finally {
          busy = false;
        }
      },
      close: () => {
        if (dialogIs(dialog)) closeDialog();
      },
    },
  );
  show(host, dialog);
  // A form shown again keeps what it holds; a new one leaves no older draft behind.
  if (start) changed();
  else kept().form.clear();
}

/** Asks before deleting `event` (a repeating one: only this day, or all of it); a delete that fails is told in a toast. */
export function confirmRemove(s: Strings, host: DialogHost, event: CalendarEvent): void {
  let scope: Scope = "one";
  // Built only for a repeating event, whose dialog shows it (see the form's scope).
  const choice = () => el("ui-radio-group", {
    label: s.t("deleteScope"), value: scope, options: [{ value: "one", label: s.t("deleteOne") }, { value: "all", label: s.t("deleteAll") }],
  }, [], {
    change: ({ value }) => void (scope = value === "all" ? "all" : "one"),
  });
  const node: ElementNode<"ui-confirm"> = el(
    "ui-confirm",
    {
      open: true,
      // A title of 200 characters would fill the dialog's head: it is whole in the text under it.
      title: s.t("confirmTitle", { title: [...event.title].length > SHORT_TITLE ? `${[...event.title].slice(0, SHORT_TITLE - 1).join("")}…` : event.title }),
      text: s.t(event.repeat ? "confirmTextRepeat" : "confirmText", { title: event.title, date: s.longDay(event.date) }),
      confirmLabel: s.t("confirmDelete"),
      cancelLabel: s.t("formCancel"),
      tone: "danger",
    },
    event.repeat ? [choice()] : [],
    {
      confirm: async () => {
        send(setProp(node, "busy", true));
        const telling = tellWrite(TOAST.remove, s.t("deleting", { title: event.title }));
        try {
          await call("remove", event.repeat && scope === "one" ? { id: event.id, occurrence: event.date } : { id: event.id });
          telling.done(s.t("removed", { title: event.title }));
        } catch (error) {
          telling.failed(s.t("removeFailed", { title: event.title, reason: reason(error) }));
        }
        if (dialogIs(node)) closeDialog();
      },
      close: () => {
        if (dialogIs(node)) closeDialog();
      },
    },
  );
  show(host, node);
}
