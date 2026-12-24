//! Movement: values that go to where they are sent like something with weight, and can be sent
//! elsewhere halfway without a jump.

use gpui::{Instant, SpringConfig, SpringState};

/// How the picture and everything around it moves: there in about a third of a second, passing
/// its mark by a hair.
const OBJECT: SpringConfig = SpringConfig::new(210.0, 26.0, 1.0);
/// How things appear, disappear and change color: quicker, and never past their mark.
const LIGHT: SpringConfig = SpringConfig::new(900.0, 60.0, 1.0);

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    config: SpringConfig,
    state: SpringState,
    target: f32,
    /// How close counts as there, in the value's own unit.
    near: f32,
    /// When it last moved; nothing while it rests, so resting costs nothing.
    since: Option<Instant>,
}

impl Spring {
    /// Something that moves, in pixels.
    pub fn place(at: f32) -> Self {
        Self::with(OBJECT, at, 0.1)
    }

    /// A share from 0 to 1 that something moves by.
    pub fn share(at: f32) -> Self {
        Self::with(OBJECT, at, 0.001)
    }

    /// A share from 0 to 1 that something appears by.
    pub fn light(at: f32) -> Self {
        Self::with(LIGHT, at, 0.004)
    }

    fn with(config: SpringConfig, at: f32, near: f32) -> Self {
        Self {
            config,
            state: SpringState {
                position: at,
                velocity: 0.0,
            },
            target: at,
            near,
            since: None,
        }
    }

    pub fn value(&self) -> f32 {
        self.state.position
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Sends it to `target` from wherever it is, keeping its speed.
    pub fn send(&mut self, target: f32, now: Instant) {
        if target != self.target {
            self.advance(now);
            self.target = target;
            self.since = Some(now);
        }
    }

    /// Puts it at `value` at once.
    pub fn put(&mut self, value: f32) {
        *self = Self::with(self.config, value, self.near);
    }

    pub fn rests(&self) -> bool {
        self.since.is_none()
    }

    /// Moves it on to `now`. Says whether it still has some way to go.
    pub fn moves(&mut self, now: Instant, still: bool) -> bool {
        self.advance(now);
        if still || self.config.is_settled(self.state, self.target, self.near) {
            self.put(self.target);
        }
        self.since.is_some()
    }

    fn advance(&mut self, now: Instant) {
        if let Some(since) = self.since {
            let elapsed = now.saturating_duration_since(since).as_secs_f32();
            self.state = self.config.step(self.state, self.target, elapsed);
            self.since = Some(now);
        }
    }
}

/// Part of the way from `from` to `to`.
pub fn mix(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// How far `share` is between `from` and `to`, from 0 to 1: one stretch of a longer movement.
pub fn stretch(share: f32, from: f32, to: f32) -> f32 {
    ((share - from) / (to - from)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_spring_arrives_and_then_rests() {
        let start = Instant::now();
        let mut spring = Spring::place(0.0);
        assert!(!spring.moves(start, false), "at rest from the start");
        spring.send(100.0, start);
        assert!(spring.moves(start + Duration::from_millis(50), false));
        assert!(spring.value() > 0.0 && spring.value() < 100.0);
        assert!(!spring.moves(start + Duration::from_secs(2), false));
        assert_eq!(spring.value(), 100.0);
    }

    #[test]
    fn turning_back_halfway_never_jumps() {
        let start = Instant::now();
        let mut spring = Spring::share(0.0);
        spring.send(1.0, start);
        let half = start + Duration::from_millis(90);
        spring.moves(half, false);
        let before = spring.value();
        spring.send(0.0, half);
        spring.moves(half + Duration::from_millis(1), false);
        assert!((spring.value() - before).abs() < 0.02);
    }

    #[test]
    fn without_animations_it_is_there_at_once() {
        let start = Instant::now();
        let mut spring = Spring::place(0.0);
        spring.send(40.0, start);
        assert!(!spring.moves(start, true));
        assert_eq!(spring.value(), 40.0);
    }
}
