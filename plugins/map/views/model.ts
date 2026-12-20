// The Map views' logic apart from drawing: checking what the backend answers, reading the place
// form, the map's size by the view's size class, and the image's arguments.

import { MAX_ZOOM, type Place, type PlacesAnswer } from "../shared/types.ts";
import type { Camera } from "./geo.ts";

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

function isPlace(v: unknown): v is Place {
  return isObject(v) && typeof v.id === "string" && typeof v.name === "string" && typeof v.note === "string"
    && typeof v.lat === "number" && typeof v.lon === "number";
}

/** The backend's `places` answer, checked; null when it is of another shape. */
export function readPlaces(v: unknown): PlacesAnswer | null {
  if (!isObject(v) || typeof v.file !== "string" || !Array.isArray(v.places)) return null;
  return v.places.every(isPlace) ? { file: v.file, places: v.places } : null;
}

/**
 * The pixel size of the map for a view's size class. A view is told its class, never its pixels,
 * so the tab's map is as wide as the class's slots mostly are (compact under 768 px, regular to
 * 1200, wide past it): `ui-image`'s `contain` shrinks it to a narrower slot, never stretches it.
 * Each stays within the backend's 1600 × 1024 (at most 7 × 5 tiles a map).
 */
export function mapSize(size: string | undefined, panel = false): { width: number; height: number } {
  if (panel) return size === "compact" ? { width: 320, height: 192 } : { width: 512, height: 256 };
  if (size === "compact") return { width: 640, height: 640 };
  if (size === "wide") return { width: 1536, height: 864 };
  return { width: 1024, height: 640 };
}

/** What `ui-image` passes the backend's `image`; `rev` changes whenever the picture would. */
export function imageArgs(camera: Camera, size: { width: number; height: number }, extra: { selected?: string | null; crosshair?: boolean; labels?: boolean; places: string }) {
  const args: Record<string, unknown> = { lat: camera.lat, lon: camera.lon, zoom: camera.zoom, width: size.width, height: size.height };
  if (extra.selected) args.selected = extra.selected;
  if (extra.crosshair !== undefined) args.crosshair = extra.crosshair;
  if (extra.labels !== undefined) args.labels = extra.labels;
  return { args, rev: `${JSON.stringify(args)}|${extra.places}` };
}

/** A fingerprint of the places, for the image's `rev`: the map is fetched again when it changes. */
export function placesRev(places: readonly Place[]): string {
  return places.map((p) => `${p.id}:${p.lat}:${p.lon}:${p.name}`).join("|");
}

/** A coordinate typed by the person: a decimal number, with a point or a comma. */
export function parseCoordinate(text: string): number | null {
  const t = text.trim().replace(/^\+/, "");
  const normal = t.includes(".") ? t : t.replace(",", ".");
  if (!/^-?\d+(\.\d+)?$/.test(normal)) return null;
  const n = Number(normal);
  return Number.isFinite(n) ? n : null;
}

/** The form's fields as typed. */
export interface FormText {
  name: string;
  note: string;
  lat: string;
  lon: string;
}

/** The form read, or which field is wrong. */
export type FormRead =
  | { ok: true; fields: { name: string; note: string; lat: number; lon: number } }
  | { ok: false; problem: "formNoName" | "formNameLong" | "formNoteLong" | "formBadLat" | "formBadLon" };

export function readForm(text: FormText): FormRead {
  const name = text.name.trim();
  const note = text.note.trim();
  if (name === "") return { ok: false, problem: "formNoName" };
  if ([...name].length > 80) return { ok: false, problem: "formNameLong" };
  if ([...note].length > 500) return { ok: false, problem: "formNoteLong" };
  const lat = parseCoordinate(text.lat);
  if (lat === null || lat < -90 || lat > 90) return { ok: false, problem: "formBadLat" };
  const lon = parseCoordinate(text.lon);
  if (lon === null || lon < -180 || lon > 180) return { ok: false, problem: "formBadLon" };
  return { ok: true, fields: { name, note, lat, lon } };
}

/** Zoom in or out by one, within the tiles' range. */
export function zoomBy(camera: Camera, step: number): Camera {
  return { ...camera, zoom: Math.min(MAX_ZOOM, Math.max(0, camera.zoom + step)) };
}

/** A coordinate for the form and the status line: at most six decimals. */
export function coordinateText(n: number): string {
  return String(Math.round(n * 1e6) / 1e6);
}

