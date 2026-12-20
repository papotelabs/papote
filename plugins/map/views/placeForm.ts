// The Map tab's place form: one `ui-form-dialog` that adds a place (at the point clicked on
// the map, or its centre) or edits one. Built once and opened again: the shell owns the fields' values, so the
// form keeps what the person typed from their `input` events and sets them when it opens. A field
// that is wrong is told in a toast (failures.ts), as a save the backend refuses is by `save`: the
// dialog stays open with what was typed, and draws no line about it.

import { el, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Place } from "../shared/types.ts";
import { TOAST, tell } from "./failures.ts";
import { coordinateText, readForm, type FormText } from "./model.ts";
import type { Strings } from "./strings.ts";

/** What the form saves: a new place, or the place `id` changed. Answers whether it was saved; it tells its own failure. */
export type FormSave = (fields: { name: string; note: string; lat: number; lon: number }, id: string | null) => Promise<boolean>;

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

  const name = el("ui-text-field", { label: s.t("fieldName"), maxLength: 80, autoFocus: true }, [], {
    input: ({ value }) => { text = { ...text, name: value }; },
  });
  const note = el("ui-text-area", { label: s.t("fieldNote"), hint: s.t("fieldNoteHint"), rows: 3 }, [], {
    input: ({ value }) => { text = { ...text, note: value }; },
  });
  const lat = el("ui-text-field", { label: s.t("fieldLat"), maxLength: 24 }, [], {
    input: ({ value }) => { text = { ...text, lat: value }; },
  });
  const lon = el("ui-text-field", { label: s.t("fieldLon"), maxLength: 24 }, [], {
    input: ({ value }) => { text = { ...text, lon: value }; },
  });

  const dialog: ElementNode<"ui-form-dialog"> = el(
    "ui-form-dialog",
    { open: false, title: s.t("addTitle"), submitLabel: s.t("add"), cancelLabel: s.t("cancel") },
    [name, note, el("ui-row", { gap: 2, wrap: true }, [lat, lon])],
    {
      submit: () => void submit(),
      close: () => send(setProp(dialog, "open", false)),
    },
  );

  async function submit(): Promise<void> {
    const read = readForm(text);
    if (!read.ok) {
      tell(s, TOAST.save, s.t(read.problem));
      return;
    }
    send(setProp(dialog, "busy", true));
    const saved = await save(read.fields, editing);
    send(setProp(dialog, "busy", null));
    if (saved) send(setProp(dialog, "open", false));
  }

  function open(next: FormText, title: string, submitLabel: string): void {
    text = next;
    send(
      setProp(name, "value", next.name),
      setProp(note, "value", next.note),
      setProp(lat, "value", next.lat),
      setProp(lon, "value", next.lon),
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
