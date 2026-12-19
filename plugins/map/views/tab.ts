// The Map tab: a compact page header (title, the centre as its subtitle, and the map's actions),
// the map (an SVG the backend draws from OpenStreetMap's tiles, shown by `ui-image`), the places
// in a table, and a form to add or edit one. On the map, a drag pans, the wheel zooms around the
// pointer, a click near a pin selects it and a click elsewhere adds a place there; the header's
// actions do the same from the keyboard (a place is then added where the cross in the middle
// stands). The address `/w/<ws>/map?place=<id>` (the Dashboard panel's link) centres the map on a
// place. Bundled into dist/views/tab.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, onContext, onEnvironmentChange, onInit, onViewEvent, remove, send, setProp, setText, text, toast,
  reason, type ElementNode, type MutationRecord, type Tone, type ToolbarItem, type WireElement,
} from "@papote/plugin/view";
import { CHANGED, PLACE_QUERY, type Place } from "../shared/types.ts";
import { frame, pan, pinAt, pointAt, zoomAround, type Camera } from "./geo.ts";
import { coordinateText, imageArgs, mapSize, placesRev, readPlaces, zoomBy } from "./model.ts";
import { placeForm } from "./placeForm.ts";
import { strings, type Strings } from "./strings.ts";

const WORLD: Camera = { lat: 30, lon: 0, zoom: 2 };
const ATTRIBUTION_URL = "https://www.openstreetmap.org/copyright";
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
/** The status line shows the image's last failure. */
let mapFailed = false;
let toDelete: Place | null = null;
let page: ReturnType<typeof build> | null = null;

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
  else if (key === "west" || key === "east") panBy(key === "east" ? 0.5 : -0.5, 0);
  else if (key === "north" || key === "south") panBy(0, key === "south" ? 0.5 : -0.5);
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
    error: ({ message }) => {
      mapFailed = true;
      say(s.t("mapFailed", { reason: message }), "danger");
    },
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
  const status = text("");
  const statusLine = el("ui-text", { size: "small" }, [status]);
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
      el("ui-text", { size: "small" }, [el("ui-link", { href: ATTRIBUTION_URL }, [s.t("attribution")])]),
    ]),
    statusLine,
    el("ui-heading", { level: 3 }, [s.t("places")]),
    list,
  ]);
  const root = el("ui-stack", { gap: 0 }, [header, body, form.node, confirm]);
  return { root, header, image, status, statusLine, list, form, confirm, listed: false };
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root));
  return out;
}

/** The map's props for the camera, the places and the selection. */
function mapArgs() {
  return imageArgs(camera, mapSize(size), { selected, crosshair: true, places: placesRev(places) });
}

const centreText = (at: Camera): string => s.t("centre", { lat: coordinateText(at.lat), lon: coordinateText(at.lon), zoom: at.zoom });

function drawMap(): void {
  if (!page) return;
  const { args, rev } = mapArgs();
  // A new map is asked for: the last one's failure no longer stands.
  if (mapFailed) {
    mapFailed = false;
    say("");
  }
  const label = s.t("mapLabel", {
    lat: coordinateText(camera.lat), lon: coordinateText(camera.lon), zoom: camera.zoom, places: s.plural("placesCount", places.length),
  });
  send(
    setProp(page.image, "args", args),
    setProp(page.image, "rev", rev),
    setProp(page.image, "label", label),
    setProp(page.header, "meta", centreText(camera)),
  );
}

function placeRow(p: Place): WireElement {
  const actions = el("ui-row", { gap: 1 }, [
    el("ui-icon-button", { icon: "pencil", label: s.t("edit", { name: p.name }) }, [], { press: () => page?.form.openEdit(p) }),
    el("ui-icon-button", { icon: "trash-2", label: s.t("delete", { name: p.name }), tone: "danger" }, [], { press: () => askDelete(p) }),
  ]);
  return el("ui-table-row", { key: p.id }, [p.name, p.note, `${coordinateText(p.lat)}, ${coordinateText(p.lon)}`, actions]);
}

/** The list of places: a table, or an empty state. */
function drawList(): void {
  if (!page) return;
  const out: MutationRecord[] = page.listed ? [remove(page.list, 1), remove(page.list, 0)] : [];
  const note = el("ui-text", { size: "small", emphasis: "low" }, [s.t("savedIn", { file })]);
  const body = places.length === 0
    ? el("ui-empty", { title: s.t("emptyTitle"), text: s.t("emptyText"), icon: "map-pin" })
    : el("ui-table", {
      label: s.t("places"),
      selectable: true,
      ...(selected ? { selected } : {}),
      columns: [
        { label: s.t("colName") },
        { label: s.t("colNote"), hideBelow: "regular" },
        { label: s.t("colWhere"), hideBelow: "regular" },
        { label: s.t("colActions"), align: "end" },
      ],
    }, places.map(placeRow), { select: ({ key }) => focus(key) });
  out.push(insert(page.list, 0, body), insert(page.list, 1, note));
  page.listed = true;
  send(...out);
}

function say(line: string, tone: Tone | null = null): void {
  if (page) send(setText(page.status, line), setProp(page.statusLine, "tone", tone));
}

function move(next: Camera): void {
  camera = next;
  drawMap();
}

function panBy(shareX: number, shareY: number): void {
  const { width, height } = mapSize(size);
  move(pan(camera, shareX * width, shareY * height));
}

/** Centres the map on the place `id` and marks it. */
function focus(id: string): void {
  const place = places.find((p) => p.id === id);
  if (!place) {
    say(s.t("missingPlace"), "warning");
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

async function refresh(): Promise<void> {
  try {
    const answer = readPlaces(await call("places"));
    if (!answer) throw new Error(s.t("unreadable"));
    places = answer.places;
    file = answer.file;
    if (selected && !places.some((p) => p.id === selected)) selected = null;
    if (!loaded) {
      loaded = true;
      camera = frame(places, mapSize(size).width, mapSize(size).height, WORLD);
    }
    drawList();
    if (wanted) {
      const id = wanted;
      wanted = null;
      focus(id);
    } else {
      drawMap();
    }
  } catch (error) {
    say(s.t("readFailed", { reason: reason(error) }), "danger");
    drawMap();
  }
}

async function savePlace(fields: { name: string; note: string; lat: number; lon: number }, id: string | null): Promise<string | null> {
  try {
    const answer = await call<Place>(id === null ? "add" : "update", id === null ? fields : { id, ...fields });
    selected = answer.id;
    say(s.t(id === null ? "added" : "saved", { name: fields.name }), "success");
    // The backend's `places` event redraws the list and the map.
    return null;
  } catch (error) {
    return s.t("changeFailed", { reason: reason(error) });
  }
}

function askDelete(place: Place): void {
  toDelete = place;
  if (!page) return;
  send(
    setProp(page.confirm, "title", s.t("deleteTitle", { name: place.name })),
    setProp(page.confirm, "text", s.t("deleteText", { file })),
    setProp(page.confirm, "open", true),
  );
}

async function deletePlace(): Promise<void> {
  const place = toDelete;
  if (!page || !place) return;
  const confirm = page.confirm;
  send(setProp(confirm, "busy", true));
  try {
    await call("remove", { id: place.id });
    toast(s.t("deleted", { name: place.name }));
  } catch (error) {
    say(s.t("changeFailed", { reason: reason(error) }), "danger");
  } finally {
    send(setProp(confirm, "busy", null), setProp(confirm, "open", false));
    toDelete = null;
  }
}

/** The address's `?place=<id>`: centre on it, now or once the places are read. */
function useContext(context: Record<string, unknown>): void {
  const query = context.query;
  const id = typeof query === "object" && query !== null ? (query as Record<string, unknown>)[PLACE_QUERY] : undefined;
  if (typeof id !== "string" || id === "") return;
  if (loaded) focus(id);
  else wanted = id;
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
  useContext(context);
  send(...drawPage());
  await refresh();
});
