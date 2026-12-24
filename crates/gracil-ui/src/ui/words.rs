//! What a window says, which goes before what comes next takes its place.

use gpui::Instant;

use super::scene::Scene;
use super::spring::Spring;

/// What is left of the words when the next ones take their place.
const GONE: f32 = 0.12;

pub struct Words {
    said: Option<Scene>,
    seen: Spring,
    /// The number changes with them, and the name, or how the list goes.
    number_too: bool,
    name_too: bool,
}

impl Words {
    pub fn new() -> Self {
        Self {
            said: None,
            seen: Spring::light(1.0),
            number_too: true,
            name_too: true,
        }
    }

    /// Takes in what `scene` says now, and says whether anything still moves.
    pub fn follow(&mut self, scene: &Scene, now: Instant, still: bool) -> bool {
        let next = scene.subject();
        if self
            .said
            .as_ref()
            .is_some_and(|said| said.subject() != next)
        {
            if let Some(said) = &mut self.said {
                // A number that only moves on stays, and so does whatever stays the same.
                let goes_on = (said.moment, said.is_number) == (scene.moment, scene.is_number);
                self.number_too =
                    !goes_on && (said.is_number, &said.big) != (scene.is_number, &scene.big);
                self.name_too = said.lists != scene.lists
                    || said.name != scene.name && !(goes_on && scene.lists);
                if !self.number_too {
                    said.big.clone_from(&scene.big);
                }
                if !self.name_too {
                    said.name.clone_from(&scene.name);
                }
            }
            self.seen.send(0.0, now);
            self.seen.moves(now, still);
            if self.seen.value() <= GONE {
                self.seen.put(0.0);
                self.said = Some(scene.clone());
            }
        } else {
            self.said = Some(scene.clone());
        }
        if self.said.as_ref().map(Scene::subject) == Some(next) {
            self.seen.send(1.0, now);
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

    /// The same for the number, which stays when only the file changes.
    pub fn number_seen(&self) -> f32 {
        if self.number_too { self.seen() } else { 1.0 }
    }

    /// The same for the file's name, or how the list goes.
    pub fn name_seen(&self) -> f32 {
        if self.name_too { self.seen() } else { 1.0 }
    }
}
