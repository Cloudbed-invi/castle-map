//! Geometry and numbering of the diamond grid.
//!
//! Cells live on a 14x14 lattice `(u, v)`. On screen `u` runs down-right and
//! `v` runs down-left. The four outer rings hold the 160 numbered cells; the
//! middle 6x6 is the castle, with a turret in each of its corners.

/// Half the width of a cell in map units.
pub const SIZE: f64 = 24.0;
pub const LAST: i32 = 13;
pub const CELL_COUNT: u16 = 160;

/// Turret letter and lattice position.
pub const TURRETS: [(&str, i32, i32); 4] = [("N", 4, 4), ("E", 9, 4), ("S", 9, 9), ("W", 4, 9)];

/// Visible part of the map: x, y, width, height.
pub const VIEW_BOX: (f64, f64, f64, f64) = (-400.0, -50.0, 800.0, 760.0);
/// Centre of the castle.
pub const CENTER: (f64, f64) = (0.0, 312.0);

/// Number printed on a cell, or `None` for the castle and anything off-grid.
/// Each ring is numbered clockwise and ends on its top corner.
pub fn cell_number(u: i32, v: i32) -> Option<u16> {
    let ring = u.min(LAST - u).min(v).min(LAST - v);
    let first = match ring {
        0 => 109,
        1 => 65,
        2 => 29,
        3 => 1,
        _ => return None,
    };
    let (min, max) = (ring, LAST - ring);
    let side = max - min;
    let offset = if v == min && u > min {
        u - min - 1
    } else if u == max && v > min {
        side + v - min - 1
    } else if v == max && u < max {
        2 * side + max - 1 - u
    } else {
        3 * side + max - 1 - v
    };
    Some((first + offset) as u16)
}

/// Every numbered cell as `(number, u, v)`.
pub fn cells() -> impl Iterator<Item = (u16, i32, i32)> {
    (0..=LAST).flat_map(|u| (0..=LAST).filter_map(move |v| cell_number(u, v).map(|n| (n, u, v))))
}

/// Lattice position of a numbered cell.
pub fn position(cell: u16) -> Option<(i32, i32)> {
    cells().find(|c| c.0 == cell).map(|c| (c.1, c.2))
}

/// In-game `(X, Y)` to teleport to for a cell. The castle's centre is 599:599
/// and each cell is one 2x2 city.
pub fn game_coords(cell: u16) -> Option<(i32, i32)> {
    position(cell).map(|(u, v)| (612 - 2 * v, 612 - 2 * u))
}

/// March speed bonus the measured times were taken at, in percent.
pub const BASE_SPEED: f64 = 25.0;
/// What a level 80 Snow Leopard's Lightning Raid adds, in percent.
pub const PET_SPEED: f64 = 30.0;

/// Seconds to march from a cell to the castle, without and with the pet skill.
/// Times at `BASE_SPEED` use IKKEREKI3's formula from the wosnerds layout
/// planner. The pet time is an estimate: it assumes the bonuses add together
/// and speed up the travelling, but not the formula's fixed 6 seconds.
pub fn march_seconds(cell: u16) -> Option<(u32, u32)> {
    let (u, v) = position(cell)?;
    let travel = 4.2813 * 2.0 * (u as f64 - 6.5).hypot(v as f64 - 6.5);
    let faster = travel * (100.0 + BASE_SPEED) / (100.0 + BASE_SPEED + PET_SPEED);
    let total = |t: f64| (t + 6.079).round() as u32;
    Some((total(travel), total(faster)))
}

/// Lattice position to map coordinates.
pub fn to_xy(u: f64, v: f64) -> (f64, f64) {
    ((u - v) * SIZE, (u + v) * SIZE)
}

/// Map coordinates to (fractional) lattice position.
pub fn to_uv(x: f64, y: f64) -> (f64, f64) {
    ((x + y) / (2.0 * SIZE), (y - x) / (2.0 * SIZE))
}

/// Numbered cell under a point.
pub fn cell_at(x: f64, y: f64) -> Option<u16> {
    let (u, v) = to_uv(x, y);
    cell_number(u.round() as i32, v.round() as i32)
}

/// Numbered cells crossed by a straight stroke, so fast drags leave no gaps.
pub fn cells_between(from: (f64, f64), to: (f64, f64)) -> Vec<u16> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = ((dx.hypot(dy) / (SIZE / 4.0)).ceil() as usize).clamp(1, 2000);
    let mut out = Vec::new();
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        if let Some(n) = cell_at(from.0 + dx * t, from.1 + dy * t) {
            if out.last() != Some(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// Perceived brightness (0-255) of a `#rrggbb` colour.
pub fn luminance(hex: &str) -> f64 {
    let rgb = hex.strip_prefix('#').and_then(|h| u32::from_str_radix(h, 16).ok());
    let Some(rgb) = rgb else { return 255.0 };
    let channel = |shift: u32| ((rgb >> shift) & 0xff) as f64;
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// `(text, border)` colours that stay readable on a cell of colour `fill`.
pub fn cell_ink(fill: &str) -> (&'static str, &'static str) {
    if fill == "#000000" {
        ("#ffffff", "#ef4444")
    } else if luminance(fill) < 128.0 {
        ("#ffffff", "#cbd5e1")
    } else {
        ("#334155", "#94a3b8")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn numbers_every_cell_exactly_once() {
        let seen: Vec<u16> = cells().map(|c| c.0).collect();
        assert_eq!(seen.len(), CELL_COUNT as usize);
        let unique: BTreeSet<u16> = seen.into_iter().collect();
        assert_eq!(unique, (1..=CELL_COUNT).collect());
    }

    #[test]
    fn matches_the_original_numbering() {
        assert_eq!(cell_number(0, 0), Some(160));
        assert_eq!(cell_number(1, 0), Some(109));
        assert_eq!(cell_number(13, 0), Some(121));
        assert_eq!(cell_number(13, 13), Some(134));
        assert_eq!(cell_number(0, 13), Some(147));
        assert_eq!(cell_number(3, 3), Some(28));
        assert_eq!(cell_number(4, 3), Some(1));
        assert_eq!(cell_number(4, 4), None);
        assert_eq!(cell_number(-1, 5), None);
        assert_eq!(cell_number(14, 5), None);
    }

    #[test]
    fn game_coordinates_surround_the_castle() {
        // Top corner, right corner, bottom corner, left corner.
        assert_eq!(game_coords(160), Some((612, 612)));
        assert_eq!(game_coords(121), Some((612, 586)));
        assert_eq!(game_coords(134), Some((586, 586)));
        assert_eq!(game_coords(147), Some((586, 612)));
        assert_eq!(game_coords(0), None);
        let (sum_x, sum_y) = cells().filter_map(|c| game_coords(c.0)).fold((0, 0), |s, c| (s.0 + c.0, s.1 + c.1));
        assert_eq!((sum_x / 160, sum_y / 160), (599, 599));
        let unique: BTreeSet<_> = cells().map(|c| game_coords(c.0)).collect();
        assert_eq!(unique.len(), 160);
    }

    #[test]
    fn march_times() {
        assert_eq!(march_seconds(160), Some((85, 70)));
        assert_eq!(cells().filter_map(|c| march_seconds(c.0)).min(), Some((36, 30)));
        assert_eq!(cells().filter_map(|c| march_seconds(c.0)).max(), Some((85, 70)));
    }

    #[test]
    fn hit_test_finds_each_cell_and_rejects_the_rest() {
        for (n, u, v) in cells() {
            let (x, y) = to_xy(u as f64, v as f64);
            for (dx, dy) in [(0.0, 0.0), (11.0, 11.0), (-22.0, 0.0), (0.0, 22.0)] {
                assert_eq!(cell_at(x + dx, y + dy), Some(n));
            }
        }
        assert_eq!(cell_at(CENTER.0, CENTER.1), None);
        assert_eq!(cell_at(-390.0, 0.0), None);
    }

    #[test]
    fn fast_strokes_have_no_gaps() {
        let hit = cells_between(to_xy(0.0, 0.0), to_xy(13.0, 0.0));
        let row: Vec<u16> = (0..=13).filter_map(|u| cell_number(u, 0)).collect();
        assert_eq!(hit, row);
    }

    #[test]
    fn dark_cells_get_visible_borders() {
        assert_eq!(cell_ink("#000000").1, "#ef4444");
        assert_eq!(cell_ink("#1e3a8a").0, "#ffffff");
        assert_eq!(cell_ink("#ffffff").0, "#334155");
    }
}
