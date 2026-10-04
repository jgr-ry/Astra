//! Small geometry types. Physical pixels unless a name says otherwise.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Point) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub fn left(&self) -> f64 {
        self.x
    }
    pub fn top(&self) -> f64 {
        self.y
    }
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn center(&self) -> Point {
        Point::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    /// Half-open containment, so a point on a shared edge belongs to one rect only.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.left() && p.x < self.right() && p.y >= self.top() && p.y < self.bottom()
    }

    /// Shrinks the rect by `d` on every side; never below zero size.
    pub fn inset(&self, d: f64) -> Rect {
        let w = (self.width - 2.0 * d).max(0.0);
        let h = (self.height - 2.0 * d).max(0.0);
        let cx = self.x + self.width / 2.0;
        let cy = self.y + self.height / 2.0;
        Rect::new(cx - w / 2.0, cy - h / 2.0, w, h)
    }

    pub fn clamp(&self, p: Point) -> Point {
        Point::new(p.x.clamp(self.left(), self.right()), p.y.clamp(self.top(), self.bottom()))
    }

    /// Distance from `p` to the rect (0 inside).
    pub fn distance_to(&self, p: Point) -> f64 {
        self.clamp(p).distance(p)
    }

    /// `p` as fractions (0..=1) of the rect; a zero-size axis maps to 0.5.
    pub fn fraction_of(&self, p: Point) -> (f64, f64) {
        let fx = if self.width > 0.0 { (p.x - self.x) / self.width } else { 0.5 };
        let fy = if self.height > 0.0 {
            (p.y - self.y) / self.height
        } else {
            0.5
        };
        (fx.clamp(0.0, 1.0), fy.clamp(0.0, 1.0))
    }

    pub fn at_fraction(&self, fx: f64, fy: f64) -> Point {
        Point::new(
            self.x + self.width * fx.clamp(0.0, 1.0),
            self.y + self.height * fy.clamp(0.0, 1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inset_and_clamp() {
        let r = Rect::new(0.0, 0.0, 100.0, 50.0);
        let i = r.inset(10.0);
        assert_eq!(i, Rect::new(10.0, 10.0, 80.0, 30.0));
        assert_eq!(i.clamp(Point::new(-5.0, 100.0)), Point::new(10.0, 40.0));
        assert_eq!(r.inset(1000.0).width, 0.0);
    }

    #[test]
    fn fractions_round_trip() {
        let r = Rect::new(100.0, 200.0, 400.0, 100.0);
        let p = Point::new(200.0, 275.0);
        let (fx, fy) = r.fraction_of(p);
        assert_eq!(r.at_fraction(fx, fy), p);
    }

    #[test]
    fn shared_edge_belongs_to_one_rect() {
        let a = Rect::new(0.0, 0.0, 100.0, 100.0);
        let b = Rect::new(100.0, 0.0, 100.0, 100.0);
        let p = Point::new(100.0, 50.0);
        assert!(!a.contains(p));
        assert!(b.contains(p));
    }
}
