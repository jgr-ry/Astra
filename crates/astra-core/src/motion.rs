//! Springs for things Rust animates itself (the Bubble window position).
//!
//! Same integrator as the UI's `spring.ts` (both adapted from Coucou's `anim.ts`,
//! MIT, © 2026 Louis Raillé): semi-implicit Euler, sub-stepped at 240 Hz so a late
//! frame never destabilises it, parametrised by response / damping fraction.

use crate::geometry::Point;
use crate::tokens::SpringToken;

const SUBSTEP: f64 = 1.0 / 240.0;

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f64,
    pub target: f64,
    pub velocity: f64,
    omega: f64,
    zeta: f64,
}

impl Spring {
    pub fn new(value: f64, token: SpringToken) -> Self {
        let mut s = Self {
            value,
            target: value,
            velocity: 0.0,
            omega: 0.0,
            zeta: 0.0,
        };
        s.configure(token);
        s
    }

    pub fn configure(&mut self, token: SpringToken) {
        self.omega = 2.0 * std::f64::consts::PI / token.response.max(0.01);
        self.zeta = token.damping.max(0.0);
    }

    pub fn step(&mut self, dt: f64) {
        let dt = dt.clamp(0.0, 0.1);
        let steps = (dt / SUBSTEP).ceil().max(1.0) as u32;
        let h = dt / steps as f64;
        for _ in 0..steps {
            let acc = self.omega * self.omega * (self.target - self.value) - 2.0 * self.zeta * self.omega * self.velocity;
            self.velocity += acc * h;
            self.value += self.velocity * h;
        }
    }

    /// Settled within `eps` units and `eps * 10` units/s.
    pub fn settled(&self, eps: f64) -> bool {
        (self.target - self.value).abs() < eps && self.velocity.abs() < eps * 10.0
    }
}

/// Two independent springs moving a point, used for the Bubble's snap.
#[derive(Debug, Clone, Copy)]
pub struct Spring2 {
    pub x: Spring,
    pub y: Spring,
}

impl Spring2 {
    pub fn new(from: Point, velocity: Point, to: Point, token: SpringToken) -> Self {
        let mut x = Spring::new(from.x, token);
        let mut y = Spring::new(from.y, token);
        x.velocity = velocity.x;
        y.velocity = velocity.y;
        x.target = to.x;
        y.target = to.y;
        Self { x, y }
    }

    pub fn step(&mut self, dt: f64) {
        self.x.step(dt);
        self.y.step(dt);
    }

    pub fn value(&self) -> Point {
        Point::new(self.x.value, self.y.value)
    }

    pub fn velocity(&self) -> Point {
        Point::new(self.x.velocity, self.y.velocity)
    }

    pub fn settled(&self, eps: f64) -> bool {
        self.x.settled(eps) && self.y.settled(eps)
    }

    /// Jumps to the target (used when the spring is done or motion is off).
    pub fn finish(&mut self) {
        for s in [&mut self.x, &mut self.y] {
            s.value = s.target;
            s.velocity = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(mut s: Spring, seconds: f64, fps: f64) -> (Spring, f64) {
        let mut max = s.value;
        let frames = (seconds * fps) as usize;
        for _ in 0..frames {
            s.step(1.0 / fps);
            max = max.max(s.value);
        }
        (s, max)
    }

    #[test]
    fn converges_without_overshoot_when_critically_damped() {
        let mut s = Spring::new(
            0.0,
            SpringToken {
                response: 0.3,
                damping: 1.0,
            },
        );
        s.target = 100.0;
        let (s, max) = run(s, 2.0, 60.0);
        assert!(s.settled(0.5), "value {} velocity {}", s.value, s.velocity);
        assert!(max <= 100.0 + 1e-6, "overshot to {max}");
    }

    #[test]
    fn underdamped_overshoots_a_little_and_settles() {
        let mut s = Spring::new(
            0.0,
            SpringToken {
                response: 0.4,
                damping: 0.76,
            },
        );
        s.target = 100.0;
        let (s, max) = run(s, 3.0, 60.0);
        assert!(s.settled(0.5));
        assert!(max > 100.0 && max < 110.0, "overshoot should be refined, got {max}");
    }

    #[test]
    fn stable_with_dropped_frames() {
        let mut s = Spring::new(
            0.0,
            SpringToken {
                response: 0.2,
                damping: 0.5,
            },
        );
        s.target = 1.0;
        for _ in 0..20 {
            s.step(0.25); // a quarter-second hitch, repeatedly
            assert!(s.value.is_finite());
        }
        assert!((s.value - 1.0).abs() < 0.05);
    }

    #[test]
    fn release_velocity_carries_into_the_spring() {
        let token = SpringToken {
            response: 0.4,
            damping: 0.76,
        };
        let mut moving = Spring2::new(Point::new(0.0, 0.0), Point::new(2000.0, 0.0), Point::new(0.0, 0.0), token);
        moving.step(1.0 / 60.0);
        assert!(moving.value().x > 0.0, "a flick keeps going for a moment before it returns");
    }
}
