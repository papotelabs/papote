//! The places, kept in the workspace as `.papote/map/places.json`:
//!
//! ```json
//! { "version": 1, "places": [ { "id": "p_01J…", "name": "Office", "note": "", "lat": 48.85, "lon": 2.35 } ] }
//! ```
//!
//! Every change reads the file again first, so an edit made by hand or by git since the last
//! read is kept, then writes it whole beside itself and renames it over, so no reader sees half a
//! file. A file this plugin cannot read (not JSON, a newer `version`, a place out of shape) is
//! never written over: the change is refused with what is wrong. Keys a place holds that this
//! version does not know are written back as they were, for a later version's sake.

use serde_json::{Map, Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

/// The file's format; a file with a greater one was written by a newer plugin.
pub const FILE_VERSION: u64 = 1;
/// The file, inside the folder the store is given.
pub const FILE_NAME: &str = "places.json";
/// Where the file is, for messages: relative to the workspace folder.
pub const SHOWN_PATH: &str = ".papote/map/places.json";
/// The most places the file holds.
pub const MAX_PLACES: usize = 1000;
/// The longest name, in characters.
pub const MAX_NAME: usize = 80;
/// The longest note, in characters.
pub const MAX_NOTE: usize = 500;

/// One place: a pin with a name and an optional note (empty when none).
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub note: String,
    pub lat: f64,
    pub lon: f64,
    /// Keys of the file's place this version does not know, written back unchanged.
    pub extra: Map<String, Value>,
}

impl Place {
    pub fn to_json(&self) -> Value {
        let mut out = self.extra.clone();
        out.insert("id".into(), json!(self.id));
        out.insert("name".into(), json!(self.name));
        out.insert("note".into(), json!(self.note));
        out.insert("lat".into(), json!(self.lat));
        out.insert("lon".into(), json!(self.lon));
        Value::Object(out)
    }
}

/// What a new place or an edit sets: each field `None` keeps the place's own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields {
    pub name: Option<String>,
    pub note: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

impl Fields {
    /// The fields of `args` (`name`, `note`, `lat`, `lon`), each checked; absent ones are `None`.
    pub fn read(args: &Value) -> Result<Fields, String> {
        let text = |key: &str| match args.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.trim().to_owned())),
            Some(_) => Err(format!("{key} must be text.")),
        };
        let number = |key: &str| match args.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v
                .as_f64()
                .filter(|n| n.is_finite())
                .map(Some)
                .ok_or_else(|| format!("{key} must be a number.")),
        };
        let fields = Fields {
            name: text("name")?,
            note: text("note")?,
            lat: number("lat")?,
            lon: number("lon")?,
        };
        fields.check()?;
        Ok(fields)
    }

    fn check(&self) -> Result<(), String> {
        if let Some(name) = &self.name {
            check_name(name)?;
        }
        if let Some(note) = &self.note
            && note.chars().count() > MAX_NOTE
        {
            return Err(format!("The note is longer than {MAX_NOTE} characters."));
        }
        if let Some(lat) = self.lat {
            check_lat(lat)?;
        }
        if let Some(lon) = self.lon {
            check_lon(lon)?;
        }
        Ok(())
    }
}

fn check_name(name: &str) -> Result<(), String> {
    match name.chars().count() {
        0 => Err("A place needs a name.".into()),
        n if n > MAX_NAME => Err(format!("The name is longer than {MAX_NAME} characters.")),
        _ => Ok(()),
    }
}

fn check_lat(lat: f64) -> Result<(), String> {
    if (-90.0..=90.0).contains(&lat) {
        Ok(())
    } else {
        Err(format!("The latitude {lat} is not between -90 and 90."))
    }
}

fn check_lon(lon: f64) -> Result<(), String> {
    if (-180.0..=180.0).contains(&lon) {
        Ok(())
    } else {
        Err(format!("The longitude {lon} is not between -180 and 180."))
    }
}

/// The places of the file's text, checked.
pub fn parse(text: &str) -> Result<Vec<Place>, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("{SHOWN_PATH} is not valid JSON: {e}."))?;
    let version = value.get("version").and_then(Value::as_u64);
    match version {
        Some(FILE_VERSION) => {}
        Some(v) if v > FILE_VERSION => {
            return Err(format!(
                "{SHOWN_PATH} is of version {v}, written by a newer Map plugin: update the plugin to read it."
            ));
        }
        _ => return Err(format!("{SHOWN_PATH} has no \"version\": {FILE_VERSION}.")),
    }
    let list = value
        .get("places")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{SHOWN_PATH} has no \"places\" list."))?;
    list.iter()
        .enumerate()
        .map(|(i, p)| parse_place(p).map_err(|why| format!("{SHOWN_PATH}: place {}: {why}", i + 1)))
        .collect()
}

fn parse_place(value: &Value) -> Result<Place, String> {
    let object = value.as_object().ok_or("it is not an object.")?;
    let text = |key: &str| object.get(key).and_then(Value::as_str);
    let id = text("id")
        .filter(|s| !s.is_empty())
        .ok_or("it has no id.")?;
    let name = text("name").ok_or("it has no name.")?;
    check_name(name)?;
    let lat = object
        .get("lat")
        .and_then(Value::as_f64)
        .ok_or("it has no lat.")?;
    let lon = object
        .get("lon")
        .and_then(Value::as_f64)
        .ok_or("it has no lon.")?;
    check_lat(lat)?;
    check_lon(lon)?;
    let mut extra = object.clone();
    for key in ["id", "name", "note", "lat", "lon"] {
        extra.remove(key);
    }
    Ok(Place {
        id: id.to_owned(),
        name: name.to_owned(),
        note: text("note").unwrap_or_default().to_owned(),
        lat,
        lon,
        extra,
    })
}

/// The file's text for `places`.
pub fn render(places: &[Place]) -> String {
    let list: Vec<Value> = places.iter().map(Place::to_json).collect();
    let mut text =
        serde_json::to_string_pretty(&json!({ "version": FILE_VERSION, "places": list }))
            .unwrap_or_default();
    text.push('\n');
    text
}

/// The file, in its folder (`/workspace/.papote/map` in the component).
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    fn file(&self) -> PathBuf {
        self.dir.join(FILE_NAME)
    }

    /// The places; none while the file does not exist.
    pub fn load(&self) -> Result<Vec<Place>, String> {
        match fs::read_to_string(self.file()) {
            Ok(text) => parse(&text),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(format!("Could not read {SHOWN_PATH}: {e}.")),
        }
    }

    fn save(&self, places: &[Place]) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("Could not write {SHOWN_PATH}: {e}.");
        fs::create_dir_all(&self.dir).map_err(fail)?;
        let temporary = self.dir.join(format!("{FILE_NAME}.tmp"));
        fs::write(&temporary, render(places)).map_err(fail)?;
        fs::rename(&temporary, self.file()).map_err(fail)
    }

    /// Adds a place with `id`; `fields` must hold a name, a lat and a lon.
    pub fn add(&self, id: String, fields: Fields) -> Result<Place, String> {
        let mut places = self.load()?;
        if places.len() >= MAX_PLACES {
            return Err(format!(
                "{SHOWN_PATH} holds {MAX_PLACES} places already, the most it keeps."
            ));
        }
        let place = Place {
            id,
            name: fields.name.ok_or("A place needs a name.")?,
            note: fields.note.unwrap_or_default(),
            lat: fields.lat.ok_or("A place needs a latitude, lat.")?,
            lon: fields.lon.ok_or("A place needs a longitude, lon.")?,
            extra: Map::new(),
        };
        check_name(&place.name)?;
        places.push(place.clone());
        self.save(&places)?;
        Ok(place)
    }

    /// Changes the fields `fields` sets of the place `id`.
    pub fn update(&self, id: &str, fields: Fields) -> Result<Place, String> {
        let mut places = self.load()?;
        let place = places
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| no_place(id))?;
        if let Some(name) = fields.name {
            check_name(&name)?;
            place.name = name;
        }
        if let Some(note) = fields.note {
            place.note = note;
        }
        if let Some(lat) = fields.lat {
            place.lat = lat;
        }
        if let Some(lon) = fields.lon {
            place.lon = lon;
        }
        let changed = place.clone();
        self.save(&places)?;
        Ok(changed)
    }

    /// Removes the place `id`; answers it.
    pub fn remove(&self, id: &str) -> Result<Place, String> {
        let mut places = self.load()?;
        let at = places
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| no_place(id))?;
        let gone = places.remove(at);
        self.save(&places)?;
        Ok(gone)
    }
}

fn no_place(id: &str) -> String {
    format!("No place has the id {id}: it may have been removed meanwhile.")
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
