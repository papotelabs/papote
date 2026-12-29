// The Map's panel for the Dashboard plugin (`dashboard.panel`, `places`): the workspace's places on
// a small map framed around them (dots, no names), then each place as a link, one a line, that
// opens the Map tab on it (`/w/<ws>/map?place=<id>`): a link wraps a long name rather than cut it,
// and its text, the name, is its accessible name. The Dashboard hosts it in a `ui-slot`, in its own
// worker: it draws only its content, no heading and no frame. It reads the places when it starts
// ("Reading the places…" until the first read ends) and at each change (the backend's `places`
// event), never on a timer; a read that fails is told in a toast (failures.ts), and the panel keeps
// the places it read, or says they are not loaded. Bundled into dist/views/panel.js.

import {
  ROOT_ID, ReadTeller, call, el, insert, navigate, onEnvironmentChange, onInit, onViewEvent, reason, remove, send, workspaceLink,
  type MutationRecord, type WireElement,
} from "@papote/plugin/view";
import { CHANGED, PLACE_QUERY, TAB, type Place } from "../shared/types.ts";
import { TOAST, again, notLoadedPage } from "./failures.ts";
import { frame } from "./geo.ts";
import { imageArgs, mapSize, placesRev, readPlaces, shortCoordinate } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** The most places listed under the map; the rest are counted. */
const LISTED = 6;
const WORLD = { lat: 30, lon: 0, zoom: 1 };

let s: Strings = strings("en");
let size = "regular";
/** The places last read; null until a read works. */
let places: Place[] | null = null;
/** The last read failed: with no places read before, their place says so. */
let unread = false;
let drawn = false;
const placesRead = new ReadTeller(TOAST.panelPlaces);

const openMap = () => navigate(workspaceLink([TAB]));

function content(): WireElement {
  if (places === null) {
    if (unread) return notLoadedPage(s, "placesNotLoaded", () => void refresh(true));
    return el("ui-empty", { title: s.t("reading") }, [el("ui-spinner", { label: s.t("reading") })]);
  }
  if (places.length === 0) {
    return el("ui-empty", { icon: "map-pin", title: s.t("emptyTitle"), text: s.t("panelEmptyText") }, [
      el("ui-button", { tone: "primary", icon: "map" }, [s.t("openMap")], { press: openMap }),
    ]);
  }
  const box = mapSize(size, true);
  const camera = frame(places, box.width, box.height, WORLD);
  const { args, rev } = imageArgs(camera, box, { labels: false, places: placesRev(places) });
  const shown = places.slice(0, LISTED);
  const links = shown.map((p) => el("ui-link", { href: workspaceLink([TAB], { [PLACE_QUERY]: p.id }) }, [p.name]));
  const rest = places.length - shown.length;
  return el("ui-stack", { gap: 2 }, [
    // The backend draws "© OpenStreetMap contributors" inside the image, on a pale band: no second line here.
    el("ui-image", {
      label: s.t("mapLabel", { lat: shortCoordinate(camera.lat), lon: shortCoordinate(camera.lon), zoom: camera.zoom, places: s.plural("placesCount", places.length) }),
      source: "image", args, rev, fit: "contain",
    }),
    // A stack that aligns nothing: each link hugs its text, and wraps within the panel's width.
    el("ui-stack", { gap: 1 }, [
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

/** Reads the places, then draws. `asked`: by the person (Retry), so a failure is told again. */
async function refresh(asked = false): Promise<void> {
  let failure: string | null = null;
  try {
    const answer = readPlaces(await call("places"));
    if (!answer) throw new Error(s.t("unreadable"));
    places = answer.places;
  } catch (error) {
    failure = s.t("readFailed", { reason: reason(error) });
  }
  unread = failure !== null;
  placesRead.end(failure, asked, again(s, () => void refresh(true)));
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
