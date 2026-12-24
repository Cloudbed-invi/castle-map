//! Pan and zoom. The map is drawn at `x * scale + dx`, `y * scale + dy`.

use crate::grid::{CENTER, VIEW_BOX};

pub const MIN_SCALE: f64 = 0.5;
pub const MAX_SCALE: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub scale: f64,
    pub dx: f64,
    pub dy: f64,
}

impl Default for View {
    fn default() -> Self {
        Self { scale: 1.0, dx: 0.0, dy: 0.0 }
    }
}

impl View {
    /// Zoom while keeping the point `at` (in view-box units) where it is.
    pub fn zoom_at(&mut self, factor: f64, at: (f64, f64)) {
        let scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        let ratio = scale / self.scale;
        self.dx = at.0 - (at.0 - self.dx) * ratio;
        self.dy = at.1 - (at.1 - self.dy) * ratio;
        self.scale = scale;
        self.keep_visible();
    }

    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.dx += dx;
        self.dy += dy;
        self.keep_visible();
    }

    /// Bring the map point `world` to `at`, zooming in to at least `scale`.
    pub fn center_on(&mut self, world: (f64, f64), at: (f64, f64), scale: f64) {
        self.scale = self.scale.max(scale);
        self.dx = at.0 - world.0 * self.scale;
        self.dy = at.1 - world.1 * self.scale;
        self.keep_visible();
    }

    /// Never let the map be dragged completely out of sight.
    fn keep_visible(&mut self) {
        let reach = 336.0 * self.scale + 150.0;
        let mid = (VIEW_BOX.0 + VIEW_BOX.2 / 2.0, VIEW_BOX.1 + VIEW_BOX.3 / 2.0);
        let (cx, cy) = (CENTER.0 * self.scale + self.dx, CENTER.1 * self.scale + self.dy);
        self.dx += cx.clamp(mid.0 - reach, mid.0 + reach) - cx;
        self.dy += cy.clamp(mid.1 - reach, mid.1 + reach) - cy;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_pointer_anchored() {
        let mut v = View::default();
        let at = (100.0, 250.0);
        let world = |v: View| ((at.0 - v.dx) / v.scale, (at.1 - v.dy) / v.scale);
        let before = world(v);
        v.zoom_at(1.7, at);
        let after = world(v);
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
    }

    #[test]
    fn any_cell_can_be_centred() {
        for (_, u, v) in crate::grid::cells() {
            let (x, y) = crate::grid::to_xy(u as f64, v as f64);
            let mut view = View::default();
            view.center_on((x, y), (0.0, 330.0), 2.0);
            assert!((x * view.scale + view.dx).abs() < 1e-9 && (y * view.scale + view.dy - 330.0).abs() < 1e-9);
        }
    }

    #[test]
    fn limits() {
        let mut v = View::default();
        v.zoom_at(100.0, CENTER);
        assert_eq!(v.scale, MAX_SCALE);
        v.zoom_at(0.0001, CENTER);
        assert_eq!(v.scale, MIN_SCALE);
        v.pan(1e6, -1e6);
        assert!(v.dx < 1000.0 && v.dy > -1000.0);
    }
}
