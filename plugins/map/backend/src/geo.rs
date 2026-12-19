//! Web Mercator, as OpenStreetMap's tiles are cut: a world of `256 × 2^zoom` pixels a side,
//! longitude across, latitude down, cut into 256-pixel tiles named `zoom/x/y`
//! (<https://wiki.openstreetmap.org/wiki/Slippy_map_tilenames>). The views keep the same
//! arithmetic in views/geo.ts, to pan without asking the backend.

use std::f64::consts::PI;

/// A tile's side, in pixels.
pub const TILE: f64 = 256.0;
/// The most northern (and, negated, southern) latitude Web Mercator draws.
pub const MAX_LAT: f64 = 85.051_128_779_806_59;
/// The deepest zoom tile.openstreetmap.org serves.
pub const MAX_ZOOM: u8 = 19;

/// The world's side at `zoom`, in pixels.
pub fn world_size(zoom: u8) -> f64 {
    TILE * f64::from(1u32 << zoom.min(MAX_ZOOM))
}

/// The world's x of `lon` at `zoom`, in pixels from the antimeridian.
pub fn world_x(lon: f64, zoom: u8) -> f64 {
    (lon + 180.0) / 360.0 * world_size(zoom)
}

/// The world's y of `lat` at `zoom`, in pixels from the north edge; latitudes past
/// [`MAX_LAT`] are drawn on the edge.
pub fn world_y(lat: f64, zoom: u8) -> f64 {
    let sin = lat.clamp(-MAX_LAT, MAX_LAT).to_radians().sin();
    (0.5 - ((1.0 + sin) / (1.0 - sin)).ln() / (4.0 * PI)) * world_size(zoom)
}

/// A tile the view needs: its name (`x` wrapped around the world) and where its top-left corner
/// falls in the view, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileAt {
    pub zoom: u8,
    pub x: u32,
    pub y: u32,
    pub left: f64,
    pub top: f64,
}

/// What the map shows: its centre, its zoom and its size in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub lat: f64,
    pub lon: f64,
    pub zoom: u8,
    pub width: u32,
    pub height: u32,
}

impl View {
    /// The world pixel at the view's top-left corner.
    fn origin(&self) -> (f64, f64) {
        let cx = world_x(self.lon, self.zoom);
        let cy = world_y(self.lat, self.zoom);
        (
            cx - f64::from(self.width) / 2.0,
            cy - f64::from(self.height) / 2.0,
        )
    }

    /// The tiles that cover the view, row by row. Columns past the world's edge wrap around;
    /// rows past the poles are left out (drawn as background).
    pub fn tiles(&self) -> Vec<TileAt> {
        let (ox, oy) = self.origin();
        let count = 1i64 << self.zoom.min(MAX_ZOOM);
        let first_x = (ox / TILE).floor() as i64;
        let last_x = ((ox + f64::from(self.width) - 1.0) / TILE).floor() as i64;
        let first_y = ((oy / TILE).floor() as i64).max(0);
        let last_y = (((oy + f64::from(self.height) - 1.0) / TILE).floor() as i64).min(count - 1);
        let mut out = Vec::new();
        for ty in first_y..=last_y {
            for tx in first_x..=last_x {
                out.push(TileAt {
                    zoom: self.zoom,
                    x: tx.rem_euclid(count) as u32,
                    y: ty as u32,
                    left: tx as f64 * TILE - ox,
                    top: ty as f64 * TILE - oy,
                });
            }
        }
        out
    }

    /// Where `lat`, `lon` falls in the view, in pixels from its top-left corner: of the
    /// world's copies side by side, the one nearest the centre.
    pub fn project(&self, lat: f64, lon: f64) -> (f64, f64) {
        let (ox, oy) = self.origin();
        let size = world_size(self.zoom);
        let mut x = world_x(lon, self.zoom) - ox;
        let half = f64::from(self.width) / 2.0;
        while x - half > size / 2.0 {
            x -= size;
        }
        while half - x > size / 2.0 {
            x += size;
        }
        (x, world_y(lat, self.zoom) - oy)
    }
}

/// `lon` brought within -180 to 180.
pub fn wrap_lon(lon: f64) -> f64 {
    let wrapped = (lon + 180.0).rem_euclid(360.0) - 180.0;
    if wrapped == -180.0 && lon > 0.0 {
        180.0
    } else {
        wrapped
    }
}

#[cfg(test)]
#[path = "geo_tests.rs"]
mod tests;
