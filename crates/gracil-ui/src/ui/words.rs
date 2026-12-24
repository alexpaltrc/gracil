//! What a window says, which goes before what comes next takes its place.

use gpui::Instant;

use super::scene::Scene;
use super::spring::Spring;

/// What is left of the words when the next ones take their place.
const GONE: f32 = 0.12;

pub struct Words {
    said: Option<Scene>,
    seen: Spring,
    /// The number changes with them, not only the file.
    number_too: bool,
}

impl Words {
    pub fn new() -> Self {
        Self {
            said: None,
            seen: Spring::light(1.0),
            number_too: true,
        }
    }

    /// Takes in what `scene` says now, and says whether anything still moves.
    pub fn follow(&mut self, scene: &Scene, now: Instant, still: bool) -> bool {
        let next = scene.subject();
        let before = self.said.as_ref().map(Scene::subject);
        match before.filter(|before| *before != next) {
            Some(before) => {
                self.number_too =
                    (before.moment, before.is_number) != (next.moment, next.is_number);
                self.seen.send(0.0, now);
                self.seen.moves(now, still);
                if self.seen.value() <= GONE {
                    self.seen.put(0.0);
                    self.said = Some(scene.clone());
                }
            }
            None => self.said = Some(scene.clone()),
        }
        if self.said.as_ref().map(Scene::subject) == Some(next) {
            self.seen.send(1.0, now);
        } else if let Some(said) = &mut self.said
            && !self.number_too
        {
            said.big.clone_from(&scene.big);
            if said.lists && scene.lists {
                said.name.clone_from(&scene.name);
            }
        }
        self.seen.moves(now, still)
    }

    /// What is said now: `scene` itself, or what is still going away.
    pub fn said(&self, scene: &Scene) -> Scene {
        self.said.clone().unwrap_or_else(|| scene.clone())
    }

    /// How much of the words is seen.
    pub fn seen(&self) -> f32 {
        self.seen.value().clamp(0.0, 1.0)
    }

    /// The same for the number, and how the list goes, which stay when only the file changes.
    pub fn number_seen(&self) -> f32 {
        if self.number_too { self.seen() } else { 1.0 }
    }
}
