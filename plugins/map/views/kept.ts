// What the Map tab keeps so the person finds it as they left it after a tab switch (the view's worker
// is stopped), a reload or a restart (the manual is packages/plugin/src/view/kept.ts): the map's
// centre and zoom, with the place selected when it was kept (written 300 ms after the map stops
// moving), and the place form left open with what was typed in it, for the place it edits. The place
// selected is in the address (`?place=<id>`), not here. Every value read is checked.

import { keptState } from "@papote/plugin/view";
import { MAX_ZOOM } from "../shared/types.ts";
import { MAX_LAT, type Camera } from "./geo.ts";
import type { FormText } from "./model.ts";

/** The map as it was left, and the place selected then (null: none). */
export interface KeptCamera extends Camera {
  place: string | null;
}

/** The form left open: the place it edits (null: a new one) and what its fields held. */
export interface FormDraft {
  editing: string | null;
  text: FormText;
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const isText = (v: unknown): v is string => typeof v === "string";
const isNumber = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);

/** A kept camera, or undefined when it is not one the map can stand at. */
export function readCamera(v: unknown): KeptCamera | undefined {
  if (!isRecord(v) || !isNumber(v.lat) || !isNumber(v.lon) || !isNumber(v.zoom)) return undefined;
  if (Math.abs(v.lat) > MAX_LAT || Math.abs(v.lon) > 180 || !Number.isInteger(v.zoom) || v.zoom < 0 || v.zoom > MAX_ZOOM) return undefined;
  if (!(v.place === null || isText(v.place))) return undefined;
  return { lat: v.lat, lon: v.lon, zoom: v.zoom, place: v.place };
}

/** A kept form, or undefined when a field is missing. */
export function readFormDraft(v: unknown): FormDraft | undefined {
  if (!isRecord(v) || !(v.editing === null || isText(v.editing)) || !isRecord(v.text)) return undefined;
  const { name, note, lat, lon } = v.text;
  if (!isText(name) || !isText(note) || !isText(lat) || !isText(lon)) return undefined;
  return { editing: v.editing, text: { name, note, lat, lon } };
}

/** The store, declared at its first use (the tab's start): a module imported outside a view touches nothing. */
function declare() {
  const kept = keptState();
  return {
    kept,
    camera: kept.field<KeptCamera | null>("map.camera", null, readCamera, { typed: true }),
    form: kept.field<FormDraft | null>("place.draft", null, readFormDraft, { typed: true }),
  };
}

let declared: ReturnType<typeof declare> | null = null;

/** The kept values of the tab. */
export function kept(): ReturnType<typeof declare> {
  declared ??= declare();
  return declared;
}
