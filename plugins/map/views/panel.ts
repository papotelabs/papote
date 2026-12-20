// The Map's panel for the Dashboard plugin (`dashboard.panel`, `places`): the workspace's places on
// a small map framed around them (dots, no names), then each place as a link that opens the Map
// tab on it (`/w/<ws>/map?place=<id>`). The Dashboard hosts it in a `ui-slot`, in its own worker:
// it draws only its content, no heading and no frame. Bundled into dist/views/panel.js.

import {
  ROOT_ID, call, el, insert, navigate, onEnvironmentChange, onInit, onViewEvent, reason, remove, send, workspaceLink,
  type MutationRecord, type WireElement,
} from "@papote/plugin/view";
import { CHANGED, PLACE_QUERY, TAB, type Place } from "../shared/types.ts";
import { frame } from "./geo.ts";
import { imageArgs, mapSize, placesRev, readPlaces } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** The most places listed under the map; the rest are counted. */
const LISTED = 6;
const WORLD = { lat: 30, lon: 0, zoom: 1 };

let s: Strings = strings("en");
let size = "regular";
let places: Place[] | null = null;
let failure: string | null = null;
let drawn = false;

const openMap = (place?: Place) => navigate(workspaceLink([TAB], place ? { [PLACE_QUERY]: place.id } : {}));

function content(): WireElement {
  if (failure !== null) return el("ui-text", { tone: "danger", size: "small" }, [s.t("readFailed", { reason: failure })]);
  if (places === null) return el("ui-spinner", { label: s.t("title") });
  if (places.length === 0) {
    return el("ui-stack", { gap: 2, align: "start" }, [
      el("ui-text", { emphasis: "low" }, [s.t("panelEmpty")]),
      el("ui-button", { icon: "map-pin" }, [s.t("openMap")], { press: () => openMap() }),
    ]);
  }
  const box = mapSize(size, true);
  const camera = frame(places, box.width, box.height, WORLD);
  const { args, rev } = imageArgs(camera, box, { labels: false, places: placesRev(places) });
  const shown = places.slice(0, LISTED);
  const links = shown.map((p) =>
    el("ui-button", { emphasis: "low", size: "small", icon: "map-pin", label: s.t("open", { name: p.name }) }, [p.name], { press: () => openMap(p) }));
  const rest = places.length - shown.length;
  return el("ui-stack", { gap: 2 }, [
    // The backend draws "© OpenStreetMap contributors" inside the image, on a pale band: no second line here.
    el("ui-image", { label: s.t("mapLabel", { lat: camera.lat, lon: camera.lon, zoom: camera.zoom, places: s.plural("placesCount", places.length) }), source: "image", args, rev, fit: "contain" }),
    el("ui-row", { gap: 1, wrap: true, align: "center" }, [
      ...links,
      ...(rest > 0 ? [el("ui-text", { size: "small", emphasis: "low" }, [s.plural("more", rest)])] : []),
    ]),
  ]);
}

function draw(): void {
  const out: MutationRecord[] = drawn ? [remove(ROOT_ID, 0)] : [];
  out.push(insert(ROOT_ID, 0, content()));
  drawn = true;
  send(...out);
}

async function refresh(): Promise<void> {
  try {
    const answer = readPlaces(await call("places"));
    if (!answer) throw new Error(s.t("unreadable"));
    places = answer.places;
    failure = null;
  } catch (error) {
    failure = reason(error);
  }
  draw();
}

onViewEvent(CHANGED, () => refresh());

onEnvironmentChange(({ locale, size: next }) => {
  s = strings(locale);
  size = next;
  draw();
});

onInit(async (_context, init) => {
  s = strings(init.locale);
  size = init.size;
  draw();
  await refresh();
});
