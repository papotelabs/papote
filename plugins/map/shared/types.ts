// What the Map's backend and views share: the shape of a place, the event a change sends, and
// the tab's id and address parameter.

/** A place as the backend's `places` answers it (backend/src/places.rs). */
export interface Place {
  id: string;
  name: string;
  /** Empty when there is none. */
  note: string;
  lat: number;
  lon: number;
}

/** The backend's `places` answer. */
export interface PlacesAnswer {
  /** Where the places are kept, relative to the workspace folder. */
  file: string;
  places: Place[];
}

/** The event every view hears after a change (`CHANGED` in backend/src/plugin.rs). */
export const CHANGED = "places";

/** The Map tab's id (plugin.json), the first segment of its address. */
export const TAB = "map";

/** The tab address's parameter naming the place to centre on: `/w/<ws>/map?place=<id>`. */
export const PLACE_QUERY = "place";

/** The deepest zoom the tiles have (`MAX_ZOOM` in backend/src/geo.rs). */
export const MAX_ZOOM = 19;
