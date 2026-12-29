// The Map tab's place form: one `ui-form-dialog` that adds a place (at the point clicked on
// the map, or its centre) or edits one. Built once and opened again: the shell owns the fields' values, so the
// form keeps what the person typed from their `input` events and sets them when it opens. What is
// wrong is told under its field, every wrong field at once, and goes when that field is edited
// (a name too long is told as it is typed: nothing is cut); a save the backend refuses is the
// dialog's `error`, with the backend's words as its `cause`. The dialog stays open with what was typed.

import { el, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Place } from "../shared/types.ts";
import { MAX_NAME, MAX_NOTE, coordinateText, nameTooLong, readForm, type FormField, type FormText } from "./model.ts";
import type { Strings } from "./strings.ts";

/** What the form saves: a new place, or the place `id` changed. Answers null once saved, else the dialog's error and its cause. */
export type FormSave = (fields: { name: string; note: string; lat: number; lon: number }, id: string | null) => Promise<{ error: string; cause: string } | null>;

export interface PlaceForm {
  node: ElementNode<"ui-form-dialog">;
  /** Opens it to add a place at `lat`, `lon`. */
  openAdd(lat: number, lon: number): void;
  /** Opens it on `place`. */
  openEdit(place: Place): void;
}

export function placeForm(s: Strings, save: FormSave): PlaceForm {
  let text: FormText = { name: "", note: "", lat: "", lon: "" };
  let editing: string | null = null;

  /** The field `key` was edited: its error goes, but for a name still too long. */
  const edited = (key: FormField) => ({ value }: { value: string }) => {
    text = { ...text, [key]: value };
    const long = key === "name" && nameTooLong(value);
    send(setProp(fields[key], "error", long ? s.t("formNameLong", { max: MAX_NAME }) : null));
  };
  const fields: Record<FormField, ElementNode<"ui-text-field" | "ui-text-area">> = {
    name: el("ui-text-field", { label: s.t("fieldName"), hint: s.t("fieldNameHint", { max: MAX_NAME }), autoFocus: true }, [], { input: edited("name") }),
    note: el("ui-text-area", { label: s.t("fieldNote"), hint: s.t("fieldNoteHint", { max: MAX_NOTE }), rows: 3 }, [], { input: edited("note") }),
    lat: el("ui-text-field", { label: s.t("fieldLat"), maxLength: 24 }, [], { input: edited("lat") }),
    lon: el("ui-text-field", { label: s.t("fieldLon"), maxLength: 24 }, [], { input: edited("lon") }),
  };

  const dialog: ElementNode<"ui-form-dialog"> = el(
    "ui-form-dialog",
    { open: false, title: s.t("addTitle"), submitLabel: s.t("add"), cancelLabel: s.t("cancel") },
    [fields.name, fields.note, el("ui-row", { gap: 2, wrap: true }, [fields.lat, fields.lon])],
    {
      submit: () => void submit(),
      close: () => send(setProp(dialog, "open", false)),
    },
  );

  async function submit(): Promise<void> {
    const read = readForm(text);
    const problems = read.ok ? {} : read.problems;
    send(...(Object.keys(fields) as FormField[]).map((key) => {
      const problem = problems[key];
      return setProp(fields[key], "error", problem ? s.t(problem, { max: problem === "formNoteLong" ? MAX_NOTE : MAX_NAME }) : null);
    }));
    if (!read.ok) return;
    send(setProp(dialog, "busy", true), setProp(dialog, "error", null), setProp(dialog, "cause", null));
    const refused = await save(read.fields, editing);
    send(setProp(dialog, "busy", null));
    if (refused) send(setProp(dialog, "error", refused.error), setProp(dialog, "cause", refused.cause));
    else send(setProp(dialog, "open", false));
  }

  function open(next: FormText, title: string, submitLabel: string): void {
    text = next;
    send(
      ...(Object.keys(fields) as FormField[]).flatMap((key) => [setProp(fields[key], "value", next[key]), setProp(fields[key], "error", null)]),
      setProp(dialog, "error", null),
      setProp(dialog, "cause", null),
      setProp(dialog, "title", title),
      setProp(dialog, "submitLabel", submitLabel),
      setProp(dialog, "open", true),
    );
  }

  return {
    node: dialog,
    openAdd(la, lo) {
      editing = null;
      open({ name: "", note: "", lat: coordinateText(la), lon: coordinateText(lo) }, s.t("addTitle"), s.t("add"));
    },
    openEdit(place) {
      editing = place.id;
      open(
        { name: place.name, note: place.note, lat: coordinateText(place.lat), lon: coordinateText(place.lon) },
        s.t("editTitle", { name: place.name }),
        s.t("save"),
      );
    },
  };
}
