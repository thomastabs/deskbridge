//! Screen-edge maths, kept free of OS calls so it can be unit tested anywhere.

use crate::protocol::Edge;

/// A rectangle in virtual-desktop pixels (all monitors together).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w.max(1) - 1
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h.max(1) - 1
    }

    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn clamp(&self, x: i32, y: i32) -> (i32, i32) {
        (
            x.clamp(self.x, self.right()),
            y.clamp(self.y, self.bottom()),
        )
    }

    fn frac_x(&self, x: i32) -> f32 {
        ((x - self.x) as f32 / (self.w - 1).max(1) as f32).clamp(0.0, 1.0)
    }

    fn frac_y(&self, y: i32) -> f32 {
        ((y - self.y) as f32 / (self.h - 1).max(1) as f32).clamp(0.0, 1.0)
    }
}

/// Host side: if the cursor at (x, y) touches `edge`, returns where along
/// that edge it is, from 0.0 to 1.0.
pub fn edge_hit(r: &Rect, edge: Edge, x: i32, y: i32) -> Option<f32> {
    match edge {
        Edge::None => None,
        Edge::Left if x <= r.x => Some(r.frac_y(y)),
        Edge::Right if x >= r.right() => Some(r.frac_y(y)),
        Edge::Top if y <= r.y => Some(r.frac_x(x)),
        Edge::Bottom if y >= r.bottom() => Some(r.frac_x(x)),
        _ => None,
    }
}

/// The point `inset` pixels inside `edge`, at `pos` (0.0 to 1.0) along it.
pub fn point_on_edge(r: &Rect, edge: Edge, pos: f32, inset: i32) -> (i32, i32) {
    let pos = pos.clamp(0.0, 1.0);
    let along_y = r.y + (pos * (r.h - 1).max(0) as f32).round() as i32;
    let along_x = r.x + (pos * (r.w - 1).max(0) as f32).round() as i32;
    let p = match edge {
        Edge::Left => (r.x + inset, along_y),
        Edge::Right => (r.right() - inset, along_y),
        Edge::Top => (along_x, r.y + inset),
        Edge::Bottom => (along_x, r.bottom() - inset),
        Edge::None => r.center(),
    };
    r.clamp(p.0, p.1)
}

/// Client side: moving the cursor from (x, y) by (dx, dy). If that pushes it
/// past `leave_edge`, returns where along the edge it left.
pub fn leave_hit(r: &Rect, leave_edge: Edge, x: i32, y: i32, dx: i32, dy: i32) -> Option<f32> {
    let (nx, ny) = (x + dx, y + dy);
    match leave_edge {
        Edge::None => None,
        Edge::Left if dx < 0 && nx < r.x => Some(r.frac_y(y)),
        Edge::Right if dx > 0 && nx > r.right() => Some(r.frac_y(y)),
        Edge::Top if dy < 0 && ny < r.y => Some(r.frac_x(x)),
        Edge::Bottom if dy > 0 && ny > r.bottom() => Some(r.frac_x(x)),
        _ => None,
    }
}

/// Maps a virtual-desktop pixel to the 0..=65535 range `SendInput` expects
/// with `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`.
pub fn normalize_absolute(r: &Rect, x: i32, y: i32) -> (i32, i32) {
    let nx = ((x - r.x) as i64 * 65535 / (r.w - 1).max(1) as i64) as i32;
    let ny = ((y - r.y) as i64 * 65535 / (r.h - 1).max(1) as i64) as i32;
    (nx.clamp(0, 65535), ny.clamp(0, 65535))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Two 1920x1080 monitors side by side, the left one starting at x = -1920.
    const DESK: Rect = Rect {
        x: -1920,
        y: 0,
        w: 3840,
        h: 1080,
    };

    #[test]
    fn edges_are_detected_only_at_the_border() {
        assert_eq!(edge_hit(&DESK, Edge::Right, 1919, 0), Some(0.0));
        assert_eq!(edge_hit(&DESK, Edge::Right, 1918, 500), None);
        assert_eq!(edge_hit(&DESK, Edge::Left, -1920, 1079), Some(1.0));
        assert_eq!(edge_hit(&DESK, Edge::None, 1919, 0), None);
        let mid = edge_hit(&DESK, Edge::Top, 0, 0).unwrap();
        assert!((mid - 0.5).abs() < 0.01);
    }

    #[test]
    fn edge_position_round_trips() {
        let pos = edge_hit(&DESK, Edge::Right, 1919, 270).unwrap();
        // The client enters on its opposite edge at the same height.
        let (x, y) = point_on_edge(&DESK, Edge::Left, pos, 8);
        assert_eq!(x, -1912);
        assert!((y - 270).abs() <= 1);
    }

    #[test]
    fn client_leaves_only_when_pushing_out() {
        // Host's edge is Right, so the client leaves through its Left edge.
        assert!(leave_hit(&DESK, Edge::Left, -1912, 540, -20, 0).is_some());
        assert!(leave_hit(&DESK, Edge::Left, -1912, 540, -5, 0).is_none());
        assert!(leave_hit(&DESK, Edge::Left, -1920, 540, 10, 0).is_none());
        assert!(leave_hit(&DESK, Edge::None, -1920, 540, -50, 0).is_none());
    }

    #[test]
    fn absolute_coordinates_cover_the_whole_desktop() {
        assert_eq!(normalize_absolute(&DESK, -1920, 0), (0, 0));
        assert_eq!(normalize_absolute(&DESK, 1919, 1079), (65535, 65535));
        assert_eq!(normalize_absolute(&DESK, 5000, -10), (65535, 0));
    }
}
