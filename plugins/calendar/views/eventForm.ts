// The Calendar tab's two dialogs: the event form (add or edit: title, day, all day or start and
// end times, note) and the delete confirmation. Each is inserted into the tab's dialog host when
// it opens and removed when it closes, so the page under it is never drawn again for it. The form
// checks the draft as the backend will (model.ts) and shows what is wrong in the dialog; the
// backend's own refusal shows there too. A saved change comes back to the tab as `changed`.

import { call, el, insert, reason, remove, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Day } from "./dates.ts";
import { checkDraft, draftOf, emptyDraft, type CalendarEvent, type Draft } from "./model.ts";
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

/** Opens the form: `event` to edit, or a new event on `day`. */
export function openForm(s: Strings, host: DialogHost, day: Day, event?: CalendarEvent): void {
  const draft: Draft = event ? draftOf(event) : emptyDraft(day);
  let busy = false;
  // The times show only when the event is not all day: built again from the draft each time, so
  // what was typed comes back. Their hint is one line under both, so the two fields stay in line.
  const timeFields = () => el("ui-stack", { gap: 1 }, [
    el("ui-row", { gap: 2, wrap: true, align: "start" }, [
      el("ui-text-field", { label: s.t("fieldStart"), value: draft.start, placeholder: "09:00", maxLength: 5 }, [], {
        input: ({ value }) => void (draft.start = value),
      }),
      el("ui-text-field", { label: s.t("fieldEnd"), value: draft.end, placeholder: "10:00", maxLength: 5 }, [], {
        input: ({ value }) => void (draft.end = value),
      }),
    ]),
    el("ui-text", { size: "small", emphasis: "low" }, [s.t("fieldTimeHint")]),
  ]);
  const times = el("ui-stack", { gap: 1 }, draft.allDay ? [] : [timeFields()]);
  const allDay = el("ui-checkbox", { label: s.t("fieldAllDay"), checked: draft.allDay }, [], {
    change: ({ checked }) => {
      if (checked === draft.allDay) return;
      draft.allDay = checked;
      send(checked ? remove(times, 0) : insert(times, 0, timeFields()));
    },
  });
  const dialog: ElementNode<"ui-form-dialog"> = el(
    "ui-form-dialog",
    { open: true, title: s.t(event ? "formEdit" : "formAdd"), submitLabel: s.t("formSave"), cancelLabel: s.t("formCancel") },
    [
      el("ui-stack", { gap: 3 }, [
        el("ui-text-field", { label: s.t("fieldTitle"), value: draft.title, autoFocus: true, maxLength: 200 }, [], {
          input: ({ value }) => void (draft.title = value),
        }),
        el("ui-text-field", { label: s.t("fieldDate"), value: draft.date, placeholder: "2026-12-31", maxLength: 10, hint: s.t("fieldDateHint") }, [], {
          input: ({ value }) => void (draft.date = value),
        }),
        allDay,
        times,
        el("ui-text-area", { label: s.t("fieldNote"), value: draft.note, rows: 3 }, [], {
          input: ({ value }) => void (draft.note = value),
        }),
      ]),
    ],
    {
      submit: async () => {
        if (busy) return;
        const checked = checkDraft(draft);
        if ("problem" in checked) {
          send(setProp(dialog, "error", s.problem(checked.problem)));
          return;
        }
        busy = true;
        send(setProp(dialog, "busy", true), setProp(dialog, "error", null));
        try {
          await call(event ? "update" : "add", event ? { id: event.id, ...checked.fields } : checked.fields);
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

/** Asks before deleting `event`; `onError` says why a delete failed. */
export function confirmRemove(s: Strings, host: DialogHost, event: CalendarEvent, onError: (text: string) => void): void {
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
    [],
    {
      confirm: async () => {
        send(setProp(node, "busy", true));
        try {
          await call("remove", { id: event.id });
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
