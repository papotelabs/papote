use super::*;
use papote_plugin_sdk::Server;
use std::cell::Cell;
use std::rc::Rc;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\ntile";

struct Fixture {
    _dir: tempfile::TempDir,
    server: Server<Map>,
    fetched: Rc<Cell<usize>>,
}

fn fixture() -> Fixture {
    fixture_with(PNG.to_vec())
}

/// A fixture whose server answers `tile` for every tile.
fn fixture_with(tile: Vec<u8>) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let fetched = Rc::new(Cell::new(0));
    let count = Rc::clone(&fetched);
    let tiles = Tiles::new(
        dir.path().join("cache"),
        Box::new(move |_url: &str| {
            count.set(count.get() + 1);
            Ok(tile.clone())
        }),
    );
    let mut n = 0;
    let map = Map::new(
        Store::new(dir.path().join("ws/.papote/map")),
        tiles,
        Box::new(move || {
            n += 1;
            format!("p_{n}")
        }),
    );
    Fixture {
        _dir: dir,
        server: Server::new(map),
        fetched,
    }
}

impl Fixture {
    fn ask(&mut self, method: &str, params: Value) -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let answer = self.server.handle(&line.to_string()).expect("an answer");
        serde_json::from_str(&answer).unwrap()
    }

    fn result(&mut self, method: &str, params: Value) -> Value {
        let answer = self.ask(method, params);
        assert!(answer.get("error").is_none(), "{answer}");
        answer["result"].clone()
    }

    fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.result(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
    }

    fn events(&mut self) -> usize {
        self.server
            .outbox()
            .take()
            .iter()
            .filter(|m| m.contains("\"view.event\"") && m.contains("\"places\""))
            .count()
    }
}

fn decoded_svg(answer: &Value) -> String {
    let data = answer["data"].as_str().unwrap();
    // Decode the base64 back, to read the SVG.
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits = 0u32;
    let mut held = 0;
    let mut out = Vec::new();
    for c in data.bytes().filter(|&c| c != b'=') {
        let v = alphabet.iter().position(|&a| a == c).unwrap() as u32;
        bits = (bits << 6) | v;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn adds_edits_lists_and_removes_places_and_tells_the_views() {
    let mut f = fixture();
    assert_eq!(
        f.result("places", json!({})),
        json!({ "file": SHOWN_PATH, "places": [] })
    );
    let added = f.result(
        "add",
        json!({ "name": "Office", "lat": 48.85, "lon": 2.35 }),
    );
    assert_eq!(added["id"], "p_1");
    assert_eq!(f.events(), 1);
    let edited = f.result("update", json!({ "id": "p_1", "note": "Third floor" }));
    assert_eq!(edited["note"], "Third floor");
    assert_eq!(
        f.result("places", json!({}))["places"][0]["note"],
        "Third floor"
    );
    f.result("remove", json!({ "id": "p_1" }));
    assert_eq!(f.events(), 2);
    assert_eq!(f.result("places", json!({}))["places"], json!([]));
}

#[test]
fn a_refused_change_says_why() {
    let mut f = fixture();
    let answer = f.ask("add", json!({ "name": "", "lat": 0, "lon": 0 }));
    assert_eq!(answer["error"]["message"], "A place needs a name.");
    let answer = f.ask(
        "add",
        json!({ "name": "A", "lat": 0, "lon": 0, "colour": "red" }),
    );
    assert!(
        answer["error"]["message"]
            .as_str()
            .unwrap()
            .contains("colour")
    );
    let answer = f.ask("remove", json!({ "id": "nope" }));
    assert!(
        answer["error"]["message"]
            .as_str()
            .unwrap()
            .contains("nope")
    );
    assert_eq!(f.events(), 0);
    assert_eq!(f.ask("teleport", json!({}))["error"]["code"], -32601);
}

#[test]
fn draws_the_map_with_its_tiles_and_places() {
    let mut f = fixture();
    f.result(
        "add",
        json!({ "name": "Gare & Co", "lat": 48.85, "lon": 2.35 }),
    );
    let args = json!({ "lat": 48.85, "lon": 2.35, "zoom": 12, "width": 512, "height": 256, "selected": "p_1", "crosshair": true });
    let answer = f.result("image", args.clone());
    assert_eq!(answer["mime"], "image/svg+xml");
    let svg = decoded_svg(&answer);
    assert!(svg.contains("width=\"512\" height=\"256\""));
    assert!(svg.contains("Gare &amp; Co"));
    assert!(
        svg.contains("<circle cx=\"256\" cy=\"128\" r=\"8\""),
        "the selected place in the middle"
    );
    assert!(svg.contains("data:image/png;base64,"));
    assert!(svg.contains("© OpenStreetMap contributors"));
    let first = f.fetched.get();
    assert!(first >= 6, "3 columns × 2 rows at least: {first}");
    // The second time, from the cache.
    f.result("image", args);
    assert_eq!(f.fetched.get(), first);
}

#[test]
fn draws_a_map_as_large_as_the_widest_tab() {
    let mut f = fixture();
    let answer = f.result(
        "image",
        json!({ "lat": 0, "lon": 0, "zoom": 5, "width": 1600, "height": 1024 }),
    );
    assert!(decoded_svg(&answer).contains("width=\"1600\" height=\"1024\""));
    assert!(f.fetched.get() <= 8 * 5, "{} tiles", f.fetched.get());
}

#[test]
fn a_map_of_heavy_tiles_stays_under_the_image_limit() {
    let mut heavy = PNG.to_vec();
    heavy.resize(300_000, 7);
    let mut f = fixture_with(heavy);
    let answer = f.result(
        "image",
        json!({ "lat": 0, "lon": 0, "zoom": 5, "width": 1536, "height": 864 }),
    );
    let svg = decoded_svg(&answer);
    // ui-image draws at most 2.5 MiB: six tiles of 400,000 base64 bytes inlined, the others grey.
    assert!(svg.len() <= render::MAX_BYTES, "{} bytes", svg.len());
    assert_eq!(svg.matches("data:image/png").count(), 6);
    assert!(svg.contains("fill=\"#cfd5dc\""));
}

#[test]
fn a_map_of_many_long_names_leaves_its_tiles_less_room_and_still_fits() {
    use crate::places::{MAX_NAME, MAX_PLACES};
    let mut tile = PNG.to_vec();
    tile.resize(75_000, 7);
    let mut f = fixture_with(tile);
    // The most places, each of the longest name, of the character that grows most when escaped.
    let name = "\"".repeat(MAX_NAME);
    let places: Vec<Value> = (0..MAX_PLACES)
        .map(|i| json!({ "id": format!("p_{i}"), "name": name, "note": "", "lat": 0, "lon": 0 }))
        .collect();
    let folder = f._dir.path().join("ws/.papote/map");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("places.json"),
        json!({ "version": 1, "places": places }).to_string(),
    )
    .unwrap();
    // 32 tiles: without the names, 2.4 MB of base64 would fit.
    let answer = f.result(
        "image",
        json!({ "lat": 0, "lon": 0, "zoom": 5, "width": 1600, "height": 1024, "crosshair": true }),
    );
    // As the shell counts it (packages/plugin/src/image.ts).
    let data = answer["data"].as_str().unwrap();
    assert!(data.len() / 4 * 3 <= render::MAX_BYTES, "{}", data.len());
    let svg = decoded_svg(&answer);
    assert!(svg.len() <= render::MAX_BYTES, "{} bytes", svg.len());
    assert_eq!(svg.matches("&quot;").count(), MAX_PLACES * MAX_NAME);
    let inlined = svg.matches("data:image/png").count();
    assert!((1..24).contains(&inlined), "{inlined} tiles inlined");
    assert_eq!(svg.matches("fill=\"#cfd5dc\"").count(), 32 - inlined);
    // Every tile was fetched all the same, for the cache.
    assert_eq!(f.fetched.get(), 32);
}

#[test]
fn the_panel_map_has_no_names() {
    let mut f = fixture();
    f.result(
        "add",
        json!({ "name": "Secret garden", "lat": 0, "lon": 0 }),
    );
    let answer = f.result(
        "image",
        json!({ "lat": 0, "lon": 0, "zoom": 1, "width": 256, "height": 128, "labels": false }),
    );
    assert!(!decoded_svg(&answer).contains("Secret garden"));
}

#[test]
fn refuses_a_map_out_of_bounds() {
    let mut f = fixture();
    for bad in [
        json!({ "lat": 91, "lon": 0, "zoom": 1, "width": 256, "height": 256 }),
        json!({ "lat": 0, "lon": "east", "zoom": 1, "width": 256, "height": 256 }),
        json!({ "lat": 0, "lon": 0, "zoom": 20, "width": 256, "height": 256 }),
        json!({ "lat": 0, "lon": 0, "zoom": 1, "width": 4096, "height": 256 }),
        json!({ "lat": 0, "lon": 0, "zoom": 1, "width": 256, "height": 10 }),
        json!({ "lat": 0, "lon": 0, "zoom": 1, "width": 256, "height": 256, "url": "x" }),
    ] {
        assert_eq!(
            f.ask("image", bad.clone())["error"]["code"],
            -32602,
            "{bad}"
        );
    }
}

#[test]
fn agents_list_add_and_remove_places() {
    let mut f = fixture();
    let tools = f.result("tools/list", json!({}));
    let names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["list_places", "add_place", "remove_place"]);

    let added = f.tool(
        "add_place",
        json!({ "name": "Lighthouse", "note": "Open on Sundays", "lat": 47.0, "lon": -4.5 }),
    );
    assert!(
        added["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Added \"Lighthouse\"")
    );
    let listed = f.tool("list_places", json!({}));
    assert!(
        listed["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Open on Sundays")
    );
    let removed = f.tool("remove_place", json!({ "id": "p_1" }));
    assert_eq!(
        removed["content"][0]["text"],
        "Removed \"Lighthouse\" from the map."
    );
    assert_eq!(f.events(), 2);

    let failed = f.tool("remove_place", json!({ "id": "p_1" }));
    assert_eq!(failed["isError"], true);
    assert_eq!(f.tool("fly", json!({}))["isError"], true);
}
