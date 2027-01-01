// The Map tab: a compact page header (title, the centre as its subtitle, and the map's actions),
// the map (an SVG the backend draws from OpenStreetMap's tiles, shown by `ui-image`), the places
// in a table, and a form to add or edit one. On the map, a drag pans, the wheel zooms around the
// pointer, a click near a pin selects it and a click elsewhere adds a place there; the header's
// actions do the same from the keyboard (a place is then added where the cross in the middle
// stands). The address `/w/<ws>/map?place=<id>` (the Dashboard panel's link) centres the map on a
// place, and says which place is selected. Where the map stands and the form left open are kept
// (views/kept.ts), read before the first draw. What fails (the places or the map not read, a place not deleted) is told in a toast, never
// drawn here (failures.ts); a place not saved is told in its form. The credit to OpenStreetMap is
// drawn in the image by the backend; under the map, a link to its licence. Bundled into
// dist/views/tab.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, call, el, insert, navigate, onContext, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp, tellWrite, toast,
  reason, type ElementNode, type MutationRecord, type ToolbarItem, type WireElement,
} from "@papote/plugin/view";
import { CHANGED, PLACE_QUERY, type Place } from "../shared/types.ts";
import { TOAST, again, notLoadedPage } from "./failures.ts";
import { frame, pan, panStep, pinAt, pointAt, zoomAround, type Camera } from "./geo.ts";
import { kept } from "./kept.ts";
import { imageArgs, mapSize, placesRev, readPlaces, shortCoordinate, zoomBy } from "./model.ts";
import { placeForm } from "./placeForm.ts";
import { strings, type Strings } from "./strings.ts";

const WORLD: Camera = { lat: 30, lon: 0, zoom: 2 };
const LICENCE_URL = "https://www.openstreetmap.org/copyright";
/** How near a pin, in the map's pixels, a click selects it rather than adds a place: a pin's radius and some. */
const PIN_REACH = 14;

let s: Strings = strings("en");
let size = "regular";
let camera: Camera = WORLD;
let places: Place[] = [];
let file = ".papote/map/places.json";
let selected: string | null = null;
/** The place the address asks for, until the places are read. */
let wanted: string | null = null;
let loaded = false;
/** The places were never read and the last read failed: their place says so. */
let unread = false;
/** How many times the person asked for the map again (Retry): a part of the image's `rev`. */
let mapAsks = 0;
/** The map now asked for is the person's Retry: its failure is told again. */
let mapAsked = false;
let toDelete: Place | null = null;
/** The map stands where it was kept: the first read does not frame the places. */
let cameraKept = false;
/** The place of the address as last sent or heard (null: none). */
let addressSent: string | null = null;
let page: ReturnType<typeof build> | null = null;
const placesRead = new ReadTeller(TOAST.places);
const mapRead = new ReadTeller(TOAST.image);

/** The header's actions: the same moves as the pointer's, for the keyboard and screen readers. */
function toolbarItems(): ToolbarItem[] {
  return [
    { key: "zoomIn", label: s.t("zoomIn"), icon: "zoom-in", iconOnly: true },
    { key: "zoomOut", label: s.t("zoomOut"), icon: "zoom-out", iconOnly: true },
    { key: "west", label: s.t("panWest"), icon: "arrow-left", iconOnly: true, separator: true, show: "auto" },
    { key: "north", label: s.t("panNorth"), icon: "arrow-up", iconOnly: true, show: "auto" },
    { key: "south", label: s.t("panSouth"), icon: "arrow-down", iconOnly: true, show: "auto" },
    { key: "east", label: s.t("panEast"), icon: "arrow-right", iconOnly: true, show: "auto" },
    { key: "showAll", label: s.t("showAll"), icon: "scan", show: "auto" },
    { key: "add", label: s.t("addHere"), icon: "plus", tone: "primary" },
  ];
}

function toolbarPress(key: string): void {
  if (key === "zoomIn" || key === "zoomOut") move(zoomBy(camera, key === "zoomIn" ? 1 : -1));
  else if (key === "west" || key === "east") move(pan(camera, (key === "east" ? 1 : -1) * panStep(camera.zoom, mapSize(size).width), 0));
  else if (key === "north" || key === "south") move(pan(camera, 0, (key === "south" ? 0.5 : -0.5) * mapSize(size).height));
  else if (key === "showAll") move(frame(places, mapSize(size).width, mapSize(size).height, camera));
  else if (key === "add") page?.form.openAdd(camera.lat, camera.lon);
}

/** A click: on a pin, selects its place; elsewhere, opens the form to add a place at that point. */
function clickMap(x: number, y: number, button: number): void {
  if (button !== 0) return;
  const box = mapSize(size);
  const pin = pinAt(places, camera, box, x, y, PIN_REACH);
  if (pin) {
    select(pin.id);
    return;
  }
  const at = pointAt(camera, box, x, y);
  page?.form.openAdd(at.lat, at.lon);
}

function build() {
  // Built with the camera's arguments: empty ones would make the shell fetch a map with no centre
  // before the first `drawMap`, and show its refusal under a map drawn fine.
  const { args, rev } = mapArgs();
  const image = el("ui-image", { label: s.t("title"), source: "image", args, rev, fit: "contain" }, [], {
    load: () => mapEnded(null),
    error: ({ message }) => mapEnded(s.t("mapFailed", { reason: message })),
    click: ({ x, y, button }) => clickMap(x, y, button),
    // The map is drawn again once the drag ends (a map is many tiles to send); meanwhile the
    // header says where it would stand.
    drag: ({ dx, dy }) => {
      if (page) send(setProp(page.header, "meta", centreText(pan(camera, -dx, -dy))));
    },
    dragend: ({ dx, dy }) => move(pan(camera, -dx, -dy)),
    wheel: ({ x, y, deltaY }) => move(zoomAround(camera, mapSize(size), x, y, -deltaY)),
  });
  const toolbar = el("ui-page-toolbar", { label: s.t("mapActions"), overflowLabel: s.t("moreActions"), items: toolbarItems() }, [], {
    press: ({ key }) => toolbarPress(key),
  });
  const header = el("ui-page-header", { title: s.t("title"), icon: "map", meta: centreText(camera) }, [toolbar]);
  const list = el("ui-stack", { gap: 2 }, []);
  const form = placeForm(s, savePlace);
  const confirm: ElementNode<"ui-confirm"> = el("ui-confirm", { open: false, title: "", tone: "danger", confirmLabel: s.t("deleteConfirm"), cancelLabel: s.t("cancel") }, [], {
    confirm: () => void deletePlace(),
    close: () => send(setProp(confirm, "open", false)),
  });
  const body = el("ui-stack", { gap: 3, pad: 3 }, [
    image,
    el("ui-row", { gap: 3, wrap: true, justify: "between" }, [
      el("ui-text", { size: "small", emphasis: "low" }, [s.t("hint")]),
      el("ui-text", { size: "small" }, [el("ui-link", { href: LICENCE_URL }, [s.t("mapLicence")])]),
    ]),
    el("ui-heading", { level: 3 }, [s.t("places")]),
    list,
  ]);
  // The header first: the shell keeps a tab's first `ui-page-header` in view as the page scrolls.
  const root = el("ui-stack", { gap: 0 }, [header, body, form.node, confirm]);
  return { root, header, image, list, form, confirm, listed: 0 };
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root));
  return out;
}

/** The map's props for the camera, the places and the selection; a Retry changes `rev` alone, so the same map is asked for again. */
function mapArgs() {
  const { args, rev } = imageArgs(camera, mapSize(size), { selected, crosshair: true, places: placesRev(places) });
  return { args, rev: `${rev}|${mapAsks}` };
}

/** The map asked for came (null), or could not be drawn: told when the failure is new, or when the person asked again. */
function mapEnded(failure: string | null): void {
  mapRead.end(failure, mapAsked, again(s, retryMap));
  mapAsked = false;
}

function retryMap(): void {
  mapAsks += 1;
  mapAsked = true;
  drawMap();
}

const centreText = (at: Camera): string => s.t("centre", { lat: shortCoordinate(at.lat), lon: shortCoordinate(at.lon), zoom: at.zoom });

function drawMap(): void {
  if (!page) return;
  const { args, rev } = mapArgs();
  const label = s.t("mapLabel", {
    lat: shortCoordinate(camera.lat), lon: shortCoordinate(camera.lon), zoom: camera.zoom, places: s.plural("placesCount", places.length),
  });
  send(
    setProp(page.image, "args", args),
    setProp(page.image, "rev", rev),
    setProp(page.image, "label", label),
    setProp(page.header, "meta", centreText(camera)),
  );
  keepNow();
}

/** Keeps where the map stands and the place selected (views/kept.ts), once the map stands somewhere of the person's; the place selected goes in the address. */
function keepNow(): void {
  if (!loaded && !cameraKept) return;
  const next = { ...camera, place: selected };
  if (JSON.stringify(kept().camera.get()) !== JSON.stringify(next)) kept().camera.set(next);
  if (!loaded || selected === addressSent) return;
  addressSent = selected;
  navigate({ query: selected === null ? {} : { [PLACE_QUERY]: selected }, replace: true });
}

function placeRow(p: Place): WireElement {
  const actions = el("ui-row", { gap: 1 }, [
    el("ui-icon-button", { icon: "pencil", label: s.t("edit", { name: p.name }) }, [], { press: () => page?.form.openEdit(p) }),
    el("ui-icon-button", { icon: "trash-2", label: s.t("delete", { name: p.name }), tone: "danger" }, [], { press: () => askDelete(p) }),
  ]);
  // Three columns at every width: the note, when there is one, is a quiet line under the name.
  const name = p.note === ""
    ? p.name
    : el("ui-stack", { gap: 0 }, [el("ui-text", {}, [p.name]), el("ui-text", { size: "small", emphasis: "low" }, [p.note])]);
  return el("ui-table-row", { key: p.id }, [name, s.t("where", { lat: shortCoordinate(p.lat), lon: shortCoordinate(p.lon) }), actions]);
}

/** What stands under "Places": a table with the file they are saved in, or an empty state; "Places not loaded" when they could not be read; "Reading the places…" while the first read runs. */
function listParts(): WireElement[] {
  if (!loaded) {
    if (unread) return [notLoadedPage(s, "placesNotLoaded", () => void refresh(true))];
    return [el("ui-empty", { title: s.t("reading") }, [el("ui-spinner", { label: s.t("reading") })])];
  }
  if (places.length === 0) return [el("ui-empty", { title: s.t("emptyTitle"), text: s.t("emptyText", { file }), icon: "map-pin" })];
  const table = el("ui-table", {
    label: s.t("places"),
    selectable: true,
    keep: "places",
    ...(selected ? { selected } : {}),
    columns: [{ label: s.t("colName") }, { label: s.t("colWhere") }, { label: s.t("colActions"), align: "end" }],
  }, places.map(placeRow), { select: ({ key }) => focus(key) });
  return [table, el("ui-text", { size: "small", emphasis: "low" }, [s.t("savedIn", { file })])];
}

/** Draws the list of places again. */
function drawList(): void {
  if (!page) return;
  const list = page.list;
  const out: MutationRecord[] = [];
  for (let i = page.listed - 1; i >= 0; i -= 1) out.push(remove(list, i));
  const parts = listParts();
  parts.forEach((part, i) => out.push(insert(list, i, part)));
  page.listed = parts.length;
  if (out.length > 0) send(...out);
}

function move(next: Camera): void {
  camera = next;
  drawMap();
}

/** Centres the map on the place `id` and marks it. */
function focus(id: string): void {
  const place = places.find((p) => p.id === id);
  if (!place) {
    toast(s.t("missingPlace"), { id: TOAST.missing, tone: "warning" });
    return;
  }
  selected = id;
  move({ lat: place.lat, lon: place.lon, zoom: Math.max(camera.zoom, 14) });
  drawList();
}

/** Marks the place `id` (a pin clicked on the map), leaving the map where it stands. */
function select(id: string): void {
  selected = id;
  drawMap();
  drawList();
}

/** The backend's places, checked; or why they could not be read, as the toast says it. */
async function readNow(): Promise<{ file: string; places: Place[] } | string> {
  try {
    return readPlaces(await call("places")) ?? s.t("readFailed", { reason: s.t("unreadable") });
  } catch (error) {
    return s.t("readFailed", { reason: reason(error) });
  }
}

/** Reads the places, then draws. `asked`: by the person (Retry), so a failure is told again. */
async function refresh(asked = false): Promise<void> {
  const answer = await readNow();
  const failure = typeof answer === "string" ? answer : null;
  placesRead.end(failure, asked, again(s, () => void refresh(true)));
  if (typeof answer === "string") {
    // The places read before stay; with none, their place says they are not loaded.
    unread = !loaded;
    if (unread) drawList();
    drawMap();
    return;
  }
  unread = false;
  places = answer.places;
  file = answer.file;
  if (selected && !places.some((p) => p.id === selected)) selected = null;
  const first = !loaded;
  if (first) {
    loaded = true;
    // The map stands where it was left; the first time, where it shows every place.
    if (!cameraKept) camera = frame(places, mapSize(size).width, mapSize(size).height, WORLD);
  }
  drawList();
  // The form left open comes back with what was typed, unless its place is gone.
  if (first) page?.form.restore(places);
  if (wanted) {
    const id = wanted;
    wanted = null;
    focus(id);
  } else {
    drawMap();
  }
}

/** Adds or changes a place, saying so once in a toast. Not saved, answers the form's error and its cause; the form stays. */
async function savePlace(fields: { name: string; note: string; lat: number; lon: number }, id: string | null): Promise<{ error: string; cause: string } | null> {
  const telling = tellWrite(TOAST.save, s.t("saving", { name: fields.name }));
  try {
    const answer = await call<Place>(id === null ? "add" : "update", id === null ? fields : { id, ...fields });
    selected = answer.id;
    const done = s.t(id === null ? "added" : "saved", { name: fields.name });
    if (!telling.done(done)) toast(done, { id: TOAST.save });
    // The backend's `places` event redraws the list and the map.
    return null;
  } catch (error) {
    // Told in the form; a "Saving…" toast already shown says it was not saved.
    telling.done(s.t("notSaved", { name: fields.name }));
    const why = reason(error);
    return { error: s.t("saveFailed", { name: fields.name, reason: why }), cause: why };
  }
}

function askDelete(place: Place): void {
  toDelete = place;
  if (!page) return;
  send(
    setProp(page.confirm, "title", s.t("deleteTitle", { name: place.name })),
    setProp(page.confirm, "text", s.t("deleteText", { name: place.name, file })),
    setProp(page.confirm, "open", true),
  );
}

async function deletePlace(): Promise<void> {
  const place = toDelete;
  if (!page || !place) return;
  const confirm = page.confirm;
  send(setProp(confirm, "busy", true));
  const telling = tellWrite(TOAST.remove, s.t("deleting", { name: place.name }));
  try {
    await call("remove", { id: place.id });
    const done = s.t("deleted", { name: place.name });
    // Said in a toast either way: in the place of its start's when that was told.
    if (!telling.done(done)) toast(done, { id: TOAST.remove });
  } catch (error) {
    telling.failed(s.t("deleteFailed", { name: place.name, reason: reason(error) }));
  } finally {
    send(setProp(confirm, "busy", null), setProp(confirm, "open", false));
    toDelete = null;
  }
}

/** The address's `?place=<id>`, or null. */
function placeOf(context: Record<string, unknown>): string | null {
  const query = context.query;
  const id = typeof query === "object" && query !== null ? (query as Record<string, unknown>)[PLACE_QUERY] : undefined;
  return typeof id === "string" && id !== "" ? id : null;
}

/** The address's `?place=<id>`: centre on it, now or once the places are read. The tab's own address, heard back, changes nothing. */
function useContext(context: Record<string, unknown>): void {
  const id = placeOf(context);
  if (id === null || id === addressSent) return;
  addressSent = id;
  if (loaded) focus(id);
  else wanted = id;
}

/**
 * At the start: the map stands where it was kept. The place the address names is selected where the
 * map was left when it is the one selected then (the tab shown again); another (a link) is centred on.
 */
function takeKept(context: Record<string, unknown>): void {
  const left = kept().camera.get();
  const id = placeOf(context);
  if (left === null) {
    useContext(context);
    return;
  }
  camera = { lat: left.lat, lon: left.lon, zoom: left.zoom };
  cameraKept = true;
  if (id !== null && id === left.place) {
    selected = id;
    addressSent = id;
  } else useContext(context);
}

onViewEvent(CHANGED, () => refresh());

onContext(useContext);

onEnvironmentChange(({ locale, size: next }, changed) => {
  if (changed.includes("size")) size = next;
  if (changed.includes("locale")) {
    s = strings(locale);
    send(...drawPage());
    drawList();
  }
  drawMap();
});

onInit(async (context, init) => {
  s = strings(init.locale);
  size = init.size;
  // What was kept comes back before the first draw.
  await kept().kept.load();
  takeKept(context);
  send(...drawPage());
  drawList();
  await refresh();
});
