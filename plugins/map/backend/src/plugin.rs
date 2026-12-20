//! The Map's handlers and tools, on `papote-plugin-sdk`. The views call `places`, `add`,
//! `update`, `remove` and `image` (the map as an SVG, for `ui-image`); agents get the tools
//! `list_places`, `add_place` and `remove_place`. After each change every open view of the
//! plugin hears the event [`CHANGED`] and reads the places again.

use crate::geo::{MAX_ZOOM, View, wrap_lon};
use crate::places::{Fields, Place, SHOWN_PATH, Store};
use crate::render::{self, Pin, Scene};
use crate::tiles::Tiles;
use papote_plugin_sdk::{Args, Outbox, Plugin, RpcError, ToolCall, ToolResult};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The event every view hears after a change (`CHANGED` in shared/types.ts). No data: a view
/// reads the places again, as a list may be larger than an event carries.
pub const CHANGED: &str = "places";
/// The largest map drawn, in pixels: at most 8 × 5 tiles (7 × 5 at the tab's widest, 1536 × 864),
/// which a first draw fetches within [`FETCH_BUDGET`] on a fair connection.
pub const MAX_WIDTH: u64 = 1600;
pub const MAX_HEIGHT: u64 = 1024;
/// How long a map may spend fetching tiles; past it, only cached tiles are drawn, so the
/// answer comes within the handler's 15 s.
pub const FETCH_BUDGET: Duration = Duration::from_secs(8);

/// A new place's id.
pub type NewId = Box<dyn FnMut() -> String>;

pub struct Map {
    store: Store,
    tiles: Tiles,
    new_id: NewId,
}

impl Map {
    pub fn new(store: Store, tiles: Tiles, new_id: NewId) -> Map {
        Map {
            store,
            tiles,
            new_id,
        }
    }

    fn list(&self) -> Result<Value, String> {
        let places: Vec<Value> = self.store.load()?.iter().map(Place::to_json).collect();
        Ok(json!({ "file": SHOWN_PATH, "places": places }))
    }

    fn add(&mut self, args: &Value, out: &mut Outbox) -> Result<Value, String> {
        Args::new(args).only(&["name", "note", "lat", "lon"])?;
        let id = (self.new_id)();
        let place = self.store.add(id, Fields::read(args)?)?;
        out.event(CHANGED, json!({}));
        Ok(place.to_json())
    }

    fn update(&mut self, args: &Value, out: &mut Outbox) -> Result<Value, String> {
        let a = Args::new(args);
        a.only(&["id", "name", "note", "lat", "lon"])?;
        let id = a.string("id")?;
        let place = self.store.update(id, Fields::read(args)?)?;
        out.event(CHANGED, json!({}));
        Ok(place.to_json())
    }

    fn remove(&mut self, args: &Value, out: &mut Outbox) -> Result<Value, String> {
        let a = Args::new(args);
        a.only(&["id"])?;
        let gone = self.store.remove(a.string("id")?)?;
        out.event(CHANGED, json!({}));
        Ok(gone.to_json())
    }

    /// The map around `lat`, `lon` at `zoom`, `width` × `height`, as `ui-image` takes it.
    fn image(&mut self, args: &Value) -> Result<Value, RpcError> {
        let bad = RpcError::invalid_params;
        let a = Args::new(args);
        a.only(&[
            "lat",
            "lon",
            "zoom",
            "width",
            "height",
            "selected",
            "crosshair",
            "labels",
        ])
        .map_err(bad)?;
        let coordinate = |key: &str, limit: f64| {
            args.get(key)
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite() && n.abs() <= limit)
                .ok_or_else(|| bad(format!("{key} must be a number from -{limit} to {limit}.")))
        };
        let view = View {
            lat: coordinate("lat", 90.0)?,
            lon: wrap_lon(coordinate("lon", 360.0)?),
            zoom: a.int("zoom", 0..=u64::from(MAX_ZOOM)).map_err(bad)? as u8,
            width: a.int("width", 64..=MAX_WIDTH).map_err(bad)? as u32,
            height: a.int("height", 64..=MAX_HEIGHT).map_err(bad)? as u32,
        };
        let selected = a.opt_string("selected").map_err(bad)?;
        let crosshair = a.opt_bool("crosshair").map_err(bad)?.unwrap_or(false);
        let labels = a.opt_bool("labels").map_err(bad)?.unwrap_or(true);
        // Places that cannot be read still leave a map to look at; the list says why.
        let places = self.store.load().unwrap_or_default();
        let pins = places
            .iter()
            .map(|p| {
                let (x, y) = view.project(p.lat, p.lon);
                Pin {
                    x,
                    y,
                    name: &p.name,
                    selected: selected == Some(p.id.as_str()),
                }
            })
            .collect();
        let mut scene = Scene {
            view,
            tiles: view.tiles().into_iter().map(|t| (t, None)).collect(),
            pins,
            crosshair,
            labels,
        };
        // The map with every tile grey is what the pins, their names and the markup weigh: the
        // tiles' PNGs share what is left under `ui-image`'s limit, and those that do not fit (a
        // map of dense city tiles, or of many long names) stay grey. Still fetched, for the cache.
        let mut room = render::MAX_BYTES.saturating_sub(render::svg(&scene).len());
        let started = Instant::now();
        for (tile, png) in &mut scene.tiles {
            let online = started.elapsed() < FETCH_BUDGET;
            let weight = |png: &Vec<u8>| render::image_len(tile, png.len());
            *png = self
                .tiles
                .get(tile.zoom, tile.x, tile.y, online)
                .filter(|png| weight(png) <= room);
            room -= png.as_ref().map_or(0, weight);
        }
        let svg = render::svg(&scene);
        Ok(json!({ "mime": "image/svg+xml", "data": render::base64(svg.as_bytes()) }))
    }
}

impl Plugin for Map {
    const NAME: &'static str = "map";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn tools(&self) -> Value {
        let place = json!({
            "name": { "type": "string", "minLength": 1, "maxLength": 80, "description": "The place's name." },
            "note": { "type": "string", "maxLength": 500, "description": "An optional note." },
            "lat": { "type": "number", "minimum": -90, "maximum": 90, "description": "Latitude, in degrees north." },
            "lon": { "type": "number", "minimum": -180, "maximum": 180, "description": "Longitude, in degrees east." },
        });
        json!([
            {
                "name": "list_places",
                "description": format!("Lists the places saved on the workspace's map ({SHOWN_PATH}): id, name, note, lat, lon. Use it when the person asks about their map or saved places."),
                "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            },
            {
                "name": "add_place",
                "description": "Adds a place (a pin) to the workspace's map, with a name, an optional note and its coordinates. Use it when the person asks to put a place on their map.",
                "inputSchema": { "type": "object", "properties": place, "required": ["name", "lat", "lon"], "additionalProperties": false },
            },
            {
                "name": "remove_place",
                "description": "Removes a place from the workspace's map by its id (list_places gives it). Use it when the person asks to remove a saved place.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "id": { "type": "string", "description": "The place's id." } },
                    "required": ["id"],
                    "additionalProperties": false,
                },
            },
        ])
    }

    fn call_tool(&mut self, call: ToolCall<'_>, out: &mut Outbox) -> Result<ToolResult, String> {
        match call.name {
            "list_places" => {
                Args::new(call.arguments).only(&[])?;
                Ok(ToolResult::json(&self.list()?))
            }
            "add_place" => {
                let place = self.add(call.arguments, out)?;
                Ok(ToolResult::text(format!(
                    "Added {} to the map: {place}",
                    place["name"]
                )))
            }
            "remove_place" => {
                let place = self.remove(call.arguments, out)?;
                Ok(ToolResult::text(format!(
                    "Removed {} from the map.",
                    place["name"]
                )))
            }
            other => Err(format!("Unknown tool {other}.")),
        }
    }

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        match method {
            "places" => self.list().map_err(RpcError::failed),
            "add" => self.add(params, out).map_err(RpcError::failed),
            "update" => self.update(params, out).map_err(RpcError::failed),
            "remove" => self.remove(params, out).map_err(RpcError::failed),
            "image" => self.image(params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}

#[cfg(test)]
#[path = "plugin_tests.rs"]
mod tests;
