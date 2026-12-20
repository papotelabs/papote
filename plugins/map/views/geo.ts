// Web Mercator, as backend/src/geo.rs draws the tiles: what the views need to pan by a share of
// the map, and to frame every place, without asking the backend.

import { MAX_ZOOM } from "../shared/types.ts";

const TILE = 256;
export const MAX_LAT = 85.05112877980659;

/** What the map shows: its centre and its zoom. */
export interface Camera {
  lat: number;
  lon: number;
  zoom: number;
}

const worldSize = (zoom: number): number => TILE * 2 ** zoom;

/** `lon` brought within -180 to 180. */
export function wrapLon(lon: number): number {
  const wrapped = ((((lon + 180) % 360) + 360) % 360) - 180;
  return wrapped === -180 && lon > 0 ? 180 : wrapped;
}

export const clampZoom = (zoom: number): number => Math.min(MAX_ZOOM, Math.max(0, Math.round(zoom)));
const clampLat = (lat: number): number => Math.min(MAX_LAT, Math.max(-MAX_LAT, lat));

function worldX(lon: number, zoom: number): number {
  return ((lon + 180) / 360) * worldSize(zoom);
}

function worldY(lat: number, zoom: number): number {
  const sin = Math.sin((clampLat(lat) * Math.PI) / 180);
  return (0.5 - Math.log((1 + sin) / (1 - sin)) / (4 * Math.PI)) * worldSize(zoom);
}

function lonOf(x: number, zoom: number): number {
  return (x / worldSize(zoom)) * 360 - 180;
}

function latOf(y: number, zoom: number): number {
  const n = Math.PI - (2 * Math.PI * y) / worldSize(zoom);
  return (180 / Math.PI) * Math.atan(Math.sinh(n));
}

/** The camera moved by `dx`, `dy` pixels (east and south positive), kept within the world. */
export function pan(camera: Camera, dx: number, dy: number): Camera {
  const size = worldSize(camera.zoom);
  const y = Math.min(size, Math.max(0, worldY(camera.lat, camera.zoom) + dy));
  return {
    lat: round(clampLat(latOf(y, camera.zoom))),
    lon: round(wrapLon(lonOf(worldX(camera.lon, camera.zoom) + dx, camera.zoom))),
    zoom: camera.zoom,
  };
}

/** The camera that frames every place in a `width` × `height` map, with a margin; `fallback` when there is none. */
export function frame(places: readonly { lat: number; lon: number }[], width: number, height: number, fallback: Camera): Camera {
  if (places.length === 0) return fallback;
  const lats = places.map((p) => clampLat(p.lat));
  const lons = places.map((p) => p.lon);
  const north = Math.max(...lats);
  const south = Math.min(...lats);
  const east = Math.max(...lons);
  const west = Math.min(...lons);
  const centre = { lat: latOf((worldY(north, 0) + worldY(south, 0)) / 2, 0), lon: (east + west) / 2 };
  // The deepest zoom at which the box fits in the map less a 48-pixel margin; one place alone: 13.
  if (places.length === 1 || (north === south && east === west)) return { lat: round(centre.lat), lon: round(centre.lon), zoom: 13 };
  let zoom = 16;
  while (zoom > 0) {
    const w = worldX(east, zoom) - worldX(west, zoom);
    const h = worldY(south, zoom) - worldY(north, zoom);
    if (w <= width - 48 && h <= height - 48) break;
    zoom -= 1;
  }
  return { lat: round(centre.lat), lon: round(centre.lon), zoom };
}

/** Six decimals: about 10 cm, more than a pin needs, and stable in an address. */
function round(n: number): number {
  return Math.round(n * 1e6) / 1e6;
}
