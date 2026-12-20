// The Calendar tab's two dialogs: the event form (add or edit: title, day, all day or start and
// end times, note, how it repeats) and the delete confirmation. A day of a repeating event is
// edited or deleted alone (the backend skips that day; an edit makes it an event of its own) or
// with all its repeats. Each dialog is inserted into the tab's dialog host when it opens and
// removed when it closes, so the page under it is never drawn again for it. The form checks the
// draft as the backend will (model.ts) and shows what is wrong in the dialog; the backend's own
// refusal shows there too. A saved change comes back to the tab as `changed`.

import { call, el, insert, reason, remove, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Day } from "./dates.ts";
import { checkDraft, draftOf, emptyDraft, type CalendarEvent, type Draft } from "./model.ts";
import { repeatFields, slot } from "./repeatForm.ts";
import type { Strings } from "./strings.ts";

/** Where the dialogs go: a node of the page that holds nothing else. */
export type DialogHost = ElementNode<"ui-stack">;

type Dialog = ElementNode<"ui-form-dialog"> | ElementNode<"ui-confirm">;

/** The dialog shown and its host; a late answer for one already closed or replaced writes nothing. */
let shown: { host: DialogHost; node: Dialog } | null = null;

/** Removes the dialog shown, if any. */
export function closeDialog(): void {
  const s = shown;
  shown = null;
  if (s) send(remove(s.host, 0));
}

/** Forgets the dialog without removing it: its host was removed with the page. */
export function forgetDialog(): void {
  shown = null;
}

function show(host: DialogHost, node: Dialog): void {
  closeDialog();
  shown = { host, node };
  send(insert(host, 0, node));
}

function dialogIs(node: Dialog): boolean {
  return shown?.node === node;
}

type Scope = "one" | "all";

/** Opens the form: `event` to edit, or a new event on `day`. A day of a repeating event is changed alone or with all its repeats. */
export function openForm(s: Strings, host: DialogHost, day: Day, event?: CalendarEvent): void {
  const draft: Draft = event ? draftOf(event) : emptyDraft(day);
  const repeating = event?.repeat !== undefined;
  // The day shown follows the scope: the day picked for "only this day", the first day for all.
  let scope: Scope = repeating ? "one" : "all";
  const dates: Record<Scope, string> = { one: event?.date ?? day, all: draft.date };
  draft.date = dates[scope];
  let busy = false;
  // The times show only when the event is not all day: built again from the draft each time, so
  // what was picked comes back. Their hint is one line under both, so the two fields stay in line.
  const times = slot(() => draft.allDay ? null : el("ui-stack", { gap: 1 }, [
    el("ui-row", { gap: 2, wrap: true, align: "start" }, [
      el("ui-time-field", { label: s.t("fieldStart"), value: draft.start }, [], { change: ({ value }) => void (draft.start = value) }),
      el("ui-time-field", { label: s.t("fieldEnd"), value: draft.end }, [], { change: ({ value }) => void (draft.end = value) }),
    ]),
    el("ui-text", { size: "small", emphasis: "low" }, [s.t("fieldTimeHint")]),
  ]), 1);
  const allDay = el("ui-checkbox", { label: s.t("fieldAllDay"), checked: draft.allDay }, [], {
    change: ({ checked }) => {
      if (checked === draft.allDay) return;
      draft.allDay = checked;
      times.redraw();
    },
  });
  // The day, and how it repeats unless only one day of a repeating event is changed.
  const when = slot(() => {
    const repeat = scope === "all" ? repeatFields(s, draft) : null;
    return el("ui-stack", { gap: 3 }, [
      el("ui-date-field", { label: s.t(repeating && scope === "all" ? "fieldFirstDate" : "fieldDate"), value: draft.date }, [], {
        change: ({ value }) => {
          draft.date = value;
          repeat?.firstDayChanged();
        },
      }),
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
    },
  });
  const dialog: ElementNode<"ui-form-dialog"> = el(
    "ui-form-dialog",
    { open: true, title: s.t(event ? "formEdit" : "formAdd"), submitLabel: s.t("formSave"), cancelLabel: s.t("formCancel") },
    [
      el("ui-stack", { gap: 3 }, [
        ...(repeating ? [scopeSwitch()] : []),
        el("ui-text-field", { label: s.t("fieldTitle"), value: draft.title, autoFocus: true, maxLength: 200 }, [], {
          input: ({ value }) => void (draft.title = value),
        }),
        when.node,
        allDay,
        times.node,
        el("ui-text-area", { label: s.t("fieldNote"), value: draft.note, rows: 3 }, [], {
          input: ({ value }) => void (draft.note = value),
        }),
      ]),
    ],
    {
      submit: async () => {
        if (busy) return;
        const checked = checkDraft(draft, scope === "all");
        if ("problem" in checked) {
          send(setProp(dialog, "error", s.problem(checked.problem)));
          return;
        }
        busy = true;
        send(setProp(dialog, "busy", true), setProp(dialog, "error", null));
        const which = event && scope === "one" ? { id: event.id, occurrence: event.date } : event ? { id: event.id } : {};
        try {
          await call(event ? "update" : "add", { ...which, ...checked.fields });
          if (dialogIs(dialog)) closeDialog();
        } catch (error) {
          if (dialogIs(dialog)) send(setProp(dialog, "busy", null), setProp(dialog, "error", s.t("saveFailed", { reason: reason(error) })));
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
}

/** Asks before deleting `event` (a repeating one: only this day, or all of it); `onError` says why a delete failed. */
export function confirmRemove(s: Strings, host: DialogHost, event: CalendarEvent, onError: (text: string) => void): void {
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
      title: s.t("confirmTitle"),
      text: s.t("confirmText", { title: event.title, date: s.longDay(event.date) }),
      confirmLabel: s.t("confirmDelete"),
      cancelLabel: s.t("formCancel"),
      tone: "danger",
    },
    event.repeat ? [choice()] : [],
    {
      confirm: async () => {
        send(setProp(node, "busy", true));
        try {
          await call("remove", event.repeat && scope === "one" ? { id: event.id, occurrence: event.date } : { id: event.id });
        } catch (error) {
          onError(s.t("removeFailed", { reason: reason(error) }));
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
