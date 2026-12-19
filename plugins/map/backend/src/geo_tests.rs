use super::*;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn the_world_is_one_tile_at_zoom_0_and_doubles_each_level() {
    assert!(near(world_size(0), 256.0));
    assert!(near(world_size(3), 2048.0));
    assert!(near(world_size(40), world_size(MAX_ZOOM)));
}

#[test]
fn the_equator_and_the_meridian_fall_in_the_middle() {
    assert!(near(world_x(0.0, 1), 256.0));
    assert!(near(world_y(0.0, 1), 256.0));
    assert!(near(world_x(-180.0, 0), 0.0));
    assert!(near(world_y(MAX_LAT, 0), 0.0));
    // Past the edge of Mercator, drawn on the edge.
    assert!(near(world_y(90.0, 0), 0.0));
    assert!(near(world_y(-90.0, 0), 256.0));
}

#[test]
fn paris_is_in_tile_16_11_at_zoom_5() {
    let x = (world_x(2.35, 5) / TILE).floor();
    let y = (world_y(48.85, 5) / TILE).floor();
    assert_eq!((x, y), (16.0, 11.0));
}

#[test]
fn the_view_covers_itself_with_tiles() {
    let view = View {
        lat: 48.85,
        lon: 2.35,
        zoom: 5,
        width: 512,
        height: 256,
    };
    let tiles = view.tiles();
    // 512 wide on an unaligned origin: 3 columns; 256 high: 2 rows.
    assert_eq!(tiles.len(), 6);
    assert!(tiles.iter().all(|t| t.left > -256.0 && t.left < 512.0));
    assert!(tiles.iter().all(|t| t.top > -256.0 && t.top < 256.0));
    assert!(tiles.iter().any(|t| (t.x, t.y) == (16, 11)));
}

#[test]
fn columns_wrap_around_the_world_and_rows_stop_at_the_poles() {
    let view = View {
        lat: 0.0,
        lon: 0.0,
        zoom: 0,
        width: 768,
        height: 512,
    };
    let tiles = view.tiles();
    assert!(tiles.iter().all(|t| t.x == 0 && t.y == 0));
    assert_eq!(tiles.len(), 3);
    let north = View {
        lat: MAX_LAT,
        lon: 179.9,
        zoom: 2,
        width: 512,
        height: 512,
    };
    let rows: Vec<u32> = north.tiles().iter().map(|t| t.y).collect();
    assert!(rows.iter().all(|&y| y <= 1));
    assert!(
        north.tiles().iter().any(|t| t.x == 0),
        "the column past 180° wraps to 0"
    );
}

#[test]
fn a_place_at_the_centre_projects_to_the_middle() {
    let view = View {
        lat: 51.5,
        lon: -0.12,
        zoom: 10,
        width: 768,
        height: 512,
    };
    let (x, y) = view.project(51.5, -0.12);
    assert!(near(x, 384.0) && near(y, 256.0));
}

#[test]
fn a_place_across_the_antimeridian_takes_the_nearer_copy() {
    let view = View {
        lat: 0.0,
        lon: 179.0,
        zoom: 3,
        width: 512,
        height: 256,
    };
    let (x, _) = view.project(0.0, -179.0);
    // Two degrees east of the centre, not a world away.
    let step = world_size(3) / 360.0;
    assert!(near(x, 256.0 + 2.0 * step));
    let (back, _) = View {
        lon: -179.0,
        ..view
    }
    .project(0.0, 179.0);
    assert!(near(back, 256.0 - 2.0 * step));
}

#[test]
fn longitudes_wrap_into_range() {
    assert!(near(wrap_lon(190.0), -170.0));
    assert!(near(wrap_lon(-190.0), 170.0));
    assert!(near(wrap_lon(180.0), 180.0));
    assert!(near(wrap_lon(-180.0), -180.0));
    assert!(near(wrap_lon(12.5), 12.5));
}
