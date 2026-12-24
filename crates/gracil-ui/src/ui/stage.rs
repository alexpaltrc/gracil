//! The stage: the picture of the file being made lighter, the line around it that says how far
//! the work has gone, the files that wait on its left and the ones done on its right.
//!
//! Files only ever travel one way: in, lighter, out. Each picture on the stage is one actor that
//! is sent from place to place, never one that goes away while another like it appears.

use std::f32::consts::{FRAC_PI_2, PI};
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, Hsla, Instant, LineCap, LineJoin, ObjectFit, PathBuilder, PathStyle,
    StrokeOptions, Window, canvas, div, img, point, prelude::*, px,
};
use gracil_core::media::Kind;
use gracil_core::queue::JobId;

use super::icons::{Icon, icon};
use super::picture::{self, Picture};
use super::scene::{Moment, Scene, Tone};
use super::spring::{Spring, mix, stretch};
use super::theme::{Palette, faded};
use crate::app::Gracil;

/// Between a picture and the line around it.
const GAP: f32 = 6.0;
const LINE: f32 = 3.0;
/// The corners of a picture in the middle.
const CORNER: f32 = 8.0;
/// How long a file stays in the middle at the least, so a run of quick images can be followed.
const STAYS_FOR: Duration = Duration::from_millis(600);
/// How long the line is seen closed, once everything is done.
const CLOSED_FOR: Duration = Duration::from_millis(180);
/// How large a file on a pile is drawn, and how far each one peeks out behind the one before.
const PILED: f32 = 56.0;
const PEEKS: f32 = 7.0;
/// What a file with no picture yet is taken to look like.
const PLAIN_SHAPE: f32 = 1.2;
/// Past the edge of any window.
const FAR: f32 = 16_384.0;

/// A rectangle in the window.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn around(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(x - w / 2.0, y - h / 2.0, w, h)
    }

    pub fn centre(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The largest rectangle of `shape` inside this one, in its middle.
    fn fitting(self, shape: f32) -> Self {
        let (x, y) = self.centre();
        let w = self.w.min(self.h * shape);
        Self::around(x, y, w, w / shape)
    }

    fn scaled(self, by: f32) -> Self {
        let (x, y) = self.centre();
        Self::around(x, y, self.w * by, self.h * by)
    }

    fn grown(self, by: f32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.w + 2.0 * by,
            self.h + 2.0 * by,
        )
    }

    pub fn mixed(self, to: Self, share: f32) -> Self {
        Self::new(
            mix(self.x, to.x, share),
            mix(self.y, to.y, share),
            mix(self.w, to.w, share),
            mix(self.h, to.h, share),
        )
    }

    /// With its edges on whole physical pixels, `scale` to each logical one, for a line `width`
    /// wide drawn over them or for nothing but what fills it.
    pub fn snapped(self, width: f32, scale: f32) -> Self {
        let edge = |at: f32, side: f32| ((at + side * width / 2.0) * scale).round() / scale;
        let (left, top) = (edge(self.x, -1.0), edge(self.y, -1.0));
        let (right, bottom) = (edge(self.x + self.w, 1.0), edge(self.y + self.h, 1.0));
        Self::new(left, top, right - left, bottom - top).grown(-width / 2.0)
    }

    /// In the middle of `frame` to the pixel, which its size gives way to.
    fn centred_in(self, frame: Self, scale: f32) -> Self {
        let side = |at: f32, room: f32, size: f32| {
            let spare = ((room - size) * scale / 2.0).round() / scale;
            (at + spare, room - 2.0 * spare)
        };
        let ((x, w), (y, h)) = (
            side(frame.x, frame.w, self.w),
            side(frame.y, frame.h, self.h),
        );
        Self::new(x, y, w, h)
    }

    pub fn place(self) -> Div {
        div()
            .absolute()
            .left(px(self.x))
            .top(px(self.y))
            .w(px(self.w.max(0.0)))
            .h(px(self.h.max(0.0)))
    }
}

/// The nearest width that is whole physical pixels, `scale` to each logical one.
pub fn whole(width: f32, scale: f32) -> f32 {
    (width * scale).round().max(1.0) / scale
}

/// Where the stage is: the room for the picture in the middle, and how far to its sides the piles
/// stand, if there is room for them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub middle: Rect,
    pub aside: Option<f32>,
    /// Physical pixels to each logical one.
    pub scale: f32,
}

impl Role {
    /// Back to front: the piles, the latest on top; then the middle.
    fn layer(self) -> usize {
        match self {
            Role::Leaving { .. } | Role::Behind => 0,
            Role::Next(place) | Role::Done(place) => 10 - place.min(9),
            Role::Together(place) => 30 - place.min(9),
            Role::Middle => 40,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Waiting: the nearest is 0.
    Next(usize),
    Middle,
    /// Done: the latest is 0.
    Done(usize),
    /// Everything is done, and the last files stand together in the middle.
    Together(usize),
    /// Everything is done, and it goes in behind those that stand together.
    Behind,
    /// Off the list, on its way out of the window, back to the left if it never got its turn.
    Leaving {
        back: bool,
    },
}

struct Actor {
    id: JobId,
    kind: Kind,
    role: Role,
    /// Which goes in front of which. Kept on the way out.
    layer: usize,
    picture: Option<Picture>,
    shape: f32,
    /// Its own middle and size, before it is drawn lighter.
    x: Spring,
    y: Spring,
    w: Spring,
    h: Spring,
    weight: Spring,
    seen: Spring,
    /// How much of the picture has come in over the plain one, if it was slower to be had.
    drawn: Spring,
}

/// The line around the picture: where, how thick and how round.
struct Frame {
    rect: Rect,
    width: f32,
    corner: f32,
    rests: bool,
}

#[derive(Default)]
struct Shape {
    /// The line's own rectangle, which takes the shape of whatever stands in the middle.
    springs: Option<[Spring; 4]>,
}

pub struct Stage {
    actors: Vec<Actor>,
    frame: Shape,
    /// How far the line has gone, and whether it can be seen, with what is still to go.
    share: Spring,
    line: Spring,
    track: Spring,
    /// When it came full circle at the end.
    closed: Option<Instant>,
    /// What color it has, and the one it had, as it turns from one into the other.
    tone: (Tone, Tone, Spring),
    /// How much of the empty place is seen: its icon and its firmer edge.
    empty: Spring,
    /// Files are held over the window.
    lit: Spring,
    /// The file in the middle, and since when.
    middle: Option<(JobId, Instant)>,
    room: Option<Room>,
    /// Where files were let go over the window, for the next ones to come from.
    dropped_at: Option<(f32, f32)>,
}

impl Stage {
    pub fn new() -> Self {
        Self {
            actors: Vec::new(),
            frame: Shape::default(),
            share: Spring::share(0.0),
            line: Spring::light(0.0),
            track: Spring::light(1.0),
            closed: None,
            tone: (Tone::Going, Tone::Going, Spring::light(1.0)),
            empty: Spring::light(1.0),
            lit: Spring::share(0.0),
            middle: None,
            room: None,
            dropped_at: None,
        }
    }

    pub fn dropped_at(&mut self, x: f32, y: f32) {
        self.dropped_at = Some((x, y));
    }

    /// Sends everything on the stage where `scene` wants it, moves it on to `now` and says
    /// whether anything still moves.
    pub fn follow(
        &mut self,
        scene: &Scene,
        gracil: &Gracil,
        room: Room,
        lit: bool,
        cx: &mut App,
    ) -> bool {
        let now = cx.background_executor().now();
        let still = cx.reduce_motion();
        // A window being resized carries everything along at once.
        let resized = self.room.replace(room).is_some_and(|before| before != room);

        let middle = self.middle_now(scene, now);
        let waits = middle != scene.centre;
        // At the end the one in the middle stays there, and the others come to it.
        let standing = self
            .actors
            .iter()
            .find(|actor| matches!(actor.role, Role::Middle | Role::Together(0)))
            .map(|actor| actor.id)
            .filter(|id| {
                gracil
                    .outcomes
                    .get(id)
                    .is_some_and(|it| it.sizes().is_some())
            });
        // The others come once the line has been seen whole.
        let gather = still || !self.closes(scene);
        let cast = cast(scene, middle, standing, gather);
        for actor in &mut self.actors {
            if !cast.iter().any(|(id, _)| *id == actor.id) {
                actor.role = if let Some(job) = gracil.queue.get(actor.id)
                    && scene.moment != Moment::Empty
                {
                    // Still on the list, only out of sight: it tucks in behind its pile.
                    match actor.role {
                        Role::Next(_) => Role::Next(3),
                        leaving @ Role::Leaving { .. } => leaving,
                        _ if scene.moment == Moment::Finished && gather => Role::Behind,
                        _ if !job.state.is_finished() => Role::Next(3),
                        _ => Role::Done(3),
                    }
                } else {
                    let back = matches!(actor.role, Role::Next(_) | Role::Leaving { back: true });
                    Role::Leaving {
                        back: back || room.aside.is_none(),
                    }
                };
            }
        }
        for (id, role) in cast {
            let Some(job) = gracil.queue.get(id) else {
                continue;
            };
            let picture = picture::picture(job, true, cx);
            let index = self.actors.iter().position(|actor| actor.id == id);
            let is_new = index.is_none();
            // Nor is there anything to see of a pile there is no room for.
            let unseen = match role {
                Role::Next(place) | Role::Done(place) => place > 2 || room.aside.is_none(),
                _ => false,
            };
            if is_new && unseen {
                continue;
            }
            let index = index.unwrap_or_else(|| {
                let start = self.entrance(role, room);
                let mut seen = Spring::light(0.0);
                if matches!(role, Role::Middle | Role::Next(_)) {
                    // Whole from the first moment: it comes from the edge or from the pointer.
                    seen.put(1.0);
                }
                self.actors.push(Actor {
                    id,
                    kind: job.kind,
                    role,
                    layer: role.layer(),
                    picture: None,
                    shape: PLAIN_SHAPE,
                    x: Spring::place(start.0),
                    y: Spring::place(start.1),
                    w: Spring::place(start.2),
                    h: Spring::place(start.2 / PLAIN_SHAPE),
                    weight: Spring::share(1.0),
                    seen,
                    drawn: Spring::light(1.0),
                });
                self.actors.len() - 1
            });
            let actor = &mut self.actors[index];
            actor.role = role;
            actor.layer = role.layer();
            if let Some(picture) = picture {
                actor.shape = picture.shape.clamp(0.4, 2.6);
                if actor.picture.replace(picture).is_none() && !is_new {
                    actor.drawn.put(0.0);
                }
            }
        }
        // The drop point is only for the files just dropped, once they have been looked for.
        if gracil.gathering == 0 {
            self.dropped_at = None;
        }

        let mut moving = waits;
        for actor in &mut self.actors {
            let (rect, weight, seen) = actor.goal(room, scene);
            // On whole pixels, so arriving is the last thing that moves it.
            let (x, y) = rect.snapped(0.0, room.scale).centre();
            let goals = [x, y, rect.w, rect.h];
            let springs = [&mut actor.x, &mut actor.y, &mut actor.w, &mut actor.h];
            for (spring, goal) in springs.into_iter().zip(goals) {
                if resized {
                    spring.put(goal);
                } else {
                    spring.send(goal, now);
                }
                moving |= spring.moves(now, still);
            }
            actor.weight.send(weight, now);
            actor.seen.send(seen, now);
            moving |= actor.weight.moves(now, still);
            moving |= actor.seen.moves(now, still);
            actor.drawn.send(1.0, now);
            moving |= actor.drawn.moves(now, still);
        }
        self.actors
            .retain(|actor| actor.seen.target() > 0.0 || actor.seen.value() > 0.0);

        let frame = self.frame_goal(scene, room);
        let goals = [frame.x, frame.y, frame.w, frame.h];
        let springs = self
            .frame
            .springs
            .get_or_insert_with(|| goals.map(Spring::place));
        for (spring, goal) in springs.iter_mut().zip(goals) {
            if resized {
                spring.put(goal);
            } else {
                spring.send(goal, now);
            }
            moving |= spring.moves(now, still);
        }
        let finished = scene.moment == Moment::Finished;
        let share = scene
            .line
            .unwrap_or(if finished { 1.0 } else { self.share.target() });
        // Bit by bit it only has to keep up; a leap is worth seeing, if the line is seen at all.
        let small = (share - self.share.value()).abs() < 0.02 && !self.share.moves(now, still);
        if small || self.line.value() <= 0.0 {
            self.share.put(share);
        } else {
            self.share.send(share, now);
        }
        let empty = scene.moment == Moment::Empty;
        // At the end it comes full circle, and is seen so, before it goes.
        let mut closing = false;
        if finished && scene.line.is_none() && self.line.value() > 0.0 {
            let whole = self.share.value() >= 0.985;
            let since = match self.closed {
                None if whole => *self.closed.insert(now),
                since => since.unwrap_or(now),
            };
            closing = !still && now.saturating_duration_since(since) < CLOSED_FOR;
            moving |= closing;
        } else {
            self.closed = None;
        }
        let line = scene.line.is_some() || closing;
        if self.line.value() <= 0.0 {
            self.tone = (scene.tone, scene.tone, Spring::light(1.0));
        }
        self.line.send(f32::from(line && !empty), now);
        self.track.send(f32::from(empty || line), now);
        moving |= self.track.moves(now, still);
        if self.tone.1 != scene.tone {
            self.tone = (self.tone.1, scene.tone, Spring::light(0.0));
        }
        self.tone.2.send(1.0, now);
        moving |= self.tone.2.moves(now, still);
        self.empty.send(f32::from(empty), now);
        self.lit.send(f32::from(lit), now);
        moving |= self.share.moves(now, still);
        moving |= self.line.moves(now, still);
        moving |= self.empty.moves(now, still);
        moving |= self.lit.moves(now, still);
        moving
    }

    /// Whether the end is still to be seen coming full circle.
    fn closes(&self, scene: &Scene) -> bool {
        scene.moment == Moment::Finished
            && scene.line.is_none()
            && self.line.target() > 0.0
            && self.line.value() > 0.0
    }

    /// The file in the middle.
    pub fn shown(&self) -> Option<JobId> {
        self.middle.map(|(id, _)| id)
    }

    /// The file in the middle now: the scene's, once the one before it has been seen.
    fn middle_now(&mut self, scene: &Scene, now: Instant) -> Option<JobId> {
        let wanted = scene.centre;
        if let Some((shown, since)) = self.middle
            && Some(shown) != wanted
            && scene.moment == Moment::Working
            && now.saturating_duration_since(since) < STAYS_FOR
        {
            return Some(shown);
        }
        if self.middle.map(|(shown, _)| shown) != wanted {
            self.middle = wanted.map(|id| (id, now));
        }
        wanted
    }

    /// Where a file new to the stage starts: where it was let go, or past the edge it comes from.
    fn entrance(&self, role: Role, room: Room) -> (f32, f32, f32) {
        if let Some((x, y)) = self.dropped_at {
            return (x, y, PILED);
        }
        let (x, y) = room.middle.centre();
        let aside = room.aside.unwrap_or(room.middle.w * 0.6);
        match role {
            // From behind the one in the middle, where there are no piles.
            Role::Together(_) if room.aside.is_none() => (x, y, room.middle.w * 0.5),
            Role::Done(_) | Role::Together(_) | Role::Leaving { .. } => (x + aside, y, 40.0),
            _ => (-PILED, y, PILED),
        }
    }

    fn frame_goal(&self, scene: &Scene, room: Room) -> Rect {
        let standing = self
            .actors
            .iter()
            .find(|actor| matches!(actor.role, Role::Middle | Role::Together(0)));
        match standing {
            Some(actor) if scene.moment != Moment::Empty => {
                room.middle.fitting(actor.shape).grown(GAP)
            }
            _ => room.middle.fitting(1.4).grown(GAP),
        }
    }

    /// Draws the stage, taken a `share` of the way from where it stands to `header`, the small
    /// place it keeps above the list.
    pub fn draw(
        &self,
        header: Option<(Rect, f32)>,
        palette: &Palette,
        window: &Window,
    ) -> Vec<AnyElement> {
        let share = header.map_or(0.0, |(_, share)| share);
        let scale = window.scale_factor();
        let (mut waiting, mut done, mut pictures) = (Vec::new(), Vec::new(), Vec::new());

        let ends = share <= 0.0 || share >= 1.0;
        let middle = self.middle(header);
        let frame = self.frame(header, scale);
        // How far the files on their way out are from its middle.
        let mut away = f32::INFINITY;

        let mut order: Vec<&Actor> = self.actors.iter().collect();
        order.sort_by_key(|actor| actor.layer);
        for actor in order {
            let (mut rect, seen) = (actor.rect(), actor.seen.value());
            let mut corner = CORNER.min(rect.w * 0.12);
            if let Some((header, _)) = header {
                let small = header.fitting(actor.shape).scaled(actor.weight.value());
                if matches!(
                    actor.role,
                    Role::Middle | Role::Together(0) | Role::Leaving { .. }
                ) {
                    rect = rect.mixed(small, share);
                    corner = mix(corner, 4.0, share);
                } else {
                    // The piles tuck in behind the picture as it goes, and are gone once there.
                    let tucked = stretch(share, 0.0, 0.6);
                    if tucked >= 1.0 {
                        continue;
                    }
                    let hidden = middle.unwrap_or(small).scaled(0.6);
                    let (x, y) = hidden.centre();
                    let hidden = Rect::around(x, y, rect.w.min(hidden.w), rect.h.min(hidden.h));
                    rect = rect.mixed(hidden, tucked);
                }
            }
            if ends && actor.rests() {
                rect = match &frame {
                    Some(frame) if frame.rests && actor.role == Role::Middle => {
                        rect.centred_in(frame.rect.grown(-frame.width / 2.0), scale)
                    }
                    _ => rect.snapped(0.0, scale),
                };
            }
            if matches!(actor.role, Role::Leaving { .. })
                && let Some(frame) = &frame
            {
                let apart = (rect.centre().0 - frame.rect.centre().0).abs() - rect.w / 2.0;
                away = away.min(apart);
            }
            if seen > 0.0 {
                let drawn = actor.drawn.value().clamp(0.0, 1.0);
                let picture = actor.picture.as_ref();
                let layer = match actor.role {
                    Role::Next(_) if share > 0.0 => &mut waiting,
                    Role::Done(_) if share > 0.0 => &mut done,
                    _ => &mut pictures,
                };
                let mut put = |seen, picture, sign| {
                    layer.push(portrait(
                        rect,
                        corner,
                        seen,
                        picture,
                        (actor.kind, sign),
                        palette,
                        scale,
                    ));
                };
                if drawn < 1.0 {
                    // Its sign makes way before the picture is there.
                    put(seen, None, 1.0 - stretch(drawn, 0.0, 0.35));
                }
                put(seen * drawn, picture, 1.0);
            }
        }

        // The line is behind the pictures, which come in and go out over it.
        let mut drawn = Vec::new();
        // The piles go in behind the line, not between it and the picture.
        let (left, right) = match &frame {
            Some(frame) if self.track.value() > 0.0 => (frame.rect.x, frame.rect.x + frame.rect.w),
            _ => (FAR, 0.0),
        };
        for (pile, from, to) in [(waiting, 0.0, left), (done, right, FAR)] {
            if !pile.is_empty() && to > from {
                let room = Rect::new(from, 0.0, to - from, FAR).place();
                let pile = div().absolute().left(px(-from)).top_0().children(pile);
                drawn.push(room.overflow_hidden().child(pile).into_any_element());
            }
        }
        let (line, track_seen) = (self.line.value(), self.track.value());
        let (lit, empty) = (self.lit.value(), self.empty.value());
        if let Some(Frame {
            rect: frame,
            width,
            corner,
            ..
        }) = frame
            && track_seen.max(lit) > 0.0
        {
            let firmer = if palette.contrast { 1.0 } else { 0.55 };
            let track = super::theme::mix(palette.track, palette.edge, empty * firmer);
            let track = super::theme::mix(track, palette.accent, lit.clamp(0.0, 1.0));
            // Where colors are few, how thick it is tells what is still to go.
            let to_go = if palette.contrast && empty <= 0.0 && lit <= 0.0 {
                whole(1.0, scale)
            } else {
                width
            };
            drawn.push(outline(
                frame,
                corner,
                to_go,
                1.0,
                faded(track, track_seen.max(lit)),
            ));
            let color = |tone| match tone {
                Tone::Going => palette.accent,
                Tone::Held => palette.edge,
                Tone::Good => palette.good,
                Tone::Amiss => palette.warn,
            };
            let (before, tone, turned) = &self.tone;
            let color = super::theme::mix(color(*before), color(*tone), turned.value());
            drawn.push(outline(
                frame,
                corner,
                width,
                self.share.value(),
                faded(color, line),
            ));
            if empty > 0.0 {
                let (x, y) = frame.centre();
                let color = super::theme::mix(palette.soft, palette.accent, lit.clamp(0.0, 1.0));
                // Not while a file on its way out still covers its place.
                let clear = stretch(away, 24.0, 96.0);
                drawn.push(
                    Rect::around(x, y + 4.0 * lit, 32.0, 32.0)
                        .place()
                        .opacity(empty.clamp(0.0, 1.0) * clear)
                        .child(icon(Icon::Arrive, 32.0, color))
                        .into_any_element(),
                );
            }
        }
        drawn.extend(pictures);
        drawn
    }

    /// The line around the picture, as it is drawn.
    fn frame(&self, header: Option<(Rect, f32)>, scale: f32) -> Option<Frame> {
        let springs = self.frame.springs.as_ref()?;
        let share = header.map_or(0.0, |(_, share)| share);
        let (lit, empty) = (self.lit.value(), self.empty.value());
        let [x, y, w, h] = springs.map(|spring| spring.value());
        let mut rect = Rect::new(x, y, w, h);
        // Whole pixels wide at rest and on the way there, so it never thickens as it stops.
        let mut width = whole(LINE, scale);
        if let Some((header, _)) = header {
            let shape = (rect.w - 2.0 * GAP) / (rect.h - 2.0 * GAP).max(1.0);
            rect = rect.mixed(header.fitting(shape).grown(4.0), share);
            width = mix(width, whole(2.0, scale), share);
        }
        width = mix(width, whole(1.5, scale), empty * (1.0 - lit));
        rect = rect.grown(6.0 * lit);
        // Each side is sharp as soon as it stands still, whatever the others do.
        let ends = (share <= 0.0 || share >= 1.0) && self.lit.rests();
        let (across, down) = (
            ends && springs[0].rests() && springs[2].rests(),
            ends && springs[1].rests() && springs[3].rests(),
        );
        let sharp = rect.snapped(width, scale);
        if across {
            (rect.x, rect.w) = (sharp.x, sharp.w);
        }
        if down {
            (rect.y, rect.h) = (sharp.y, sharp.h);
        }
        let inner = CORNER.min((rect.w - 2.0 * GAP) * 0.12);
        Some(Frame {
            rect,
            width,
            corner: mix(inner + GAP, 8.0, share),
            rests: across && down,
        })
    }

    /// Where the picture in the middle is, to press or carry it.
    pub fn middle(&self, header: Option<(Rect, f32)>) -> Option<Rect> {
        let actor = self
            .actors
            .iter()
            .find(|actor| matches!(actor.role, Role::Middle | Role::Together(0)))?;
        let rect = actor.rect();
        Some(match header {
            Some((header, share)) => rect.mixed(
                header.fitting(actor.shape).scaled(actor.weight.value()),
                share,
            ),
            None => rect,
        })
    }

    #[cfg(test)]
    pub fn someone_in_the_middle(&self) -> bool {
        let Some(room) = self.room else { return false };
        self.actors.iter().any(|actor| {
            let rect = actor.rect();
            let (x, _) = rect.centre();
            actor.seen.value() > 0.5 && (x - room.middle.centre().0).abs() < room.middle.w * 0.75
        })
    }
}

/// Who is on the stage and where. At the end the last files stand together, once they `gather`.
fn cast(
    scene: &Scene,
    middle: Option<JobId>,
    standing: Option<JobId>,
    gather: bool,
) -> Vec<(JobId, Role)> {
    if scene.moment == Moment::Empty {
        return Vec::new();
    }
    let middle = if gather { middle } else { standing.or(middle) };
    if scene.moment == Moment::Finished && scene.done.len() > 1 && gather {
        let others = scene
            .done
            .iter()
            .copied()
            .filter(|id| Some(*id) != standing);
        return standing
            .into_iter()
            .chain(others)
            .take(3)
            .enumerate()
            .map(|(place, id)| (id, Role::Together(place)))
            .collect();
    }
    let mut cast: Vec<(JobId, Role)> = middle.map(|id| (id, Role::Middle)).into_iter().collect();
    let aside = |cast: &[(JobId, Role)], ids: &[JobId]| -> Vec<JobId> {
        ids.iter()
            .copied()
            .filter(|id| !cast.iter().any(|(other, _)| other == id))
            .collect()
    };
    for (place, id) in aside(&cast, &scene.next).into_iter().enumerate() {
        cast.push((id, Role::Next(place)));
    }
    for (place, id) in aside(&cast, &scene.done).into_iter().enumerate() {
        cast.push((id, Role::Done(place)));
    }
    cast
}

impl Actor {
    /// Where it should be, how light, and whether it is seen.
    fn goal(&self, room: Room, scene: &Scene) -> (Rect, f32, f32) {
        let (x, y) = room.middle.centre();
        let pile = |side: f32, place: usize| {
            let Some(aside) = room.aside else {
                return (Rect::around(x, y, 24.0, 24.0), 1.0, 0.0);
            };
            // Each one further back is smaller and peeks out on the far side.
            let back = place.min(3) as f32;
            let size = PILED * (1.0 - 0.14 * back);
            let mut rect = Rect::around(x + side * aside, y, size, size).fitting(self.shape);
            rect.x += side * ((PILED - rect.w) / 2.0 + PEEKS * back);
            let seen = f32::from(place < 3);
            (rect, 1.0, seen)
        };
        match self.role {
            Role::Behind => {
                let there = (self.x.value() - x).abs() < room.middle.w * 0.2;
                let rect = room.middle.fitting(self.shape).scaled(0.4);
                (rect, 1.0, f32::from(!there))
            }
            Role::Middle => (room.middle.fitting(self.shape), scene.weight, 1.0),
            Role::Next(place) => pile(-1.0, place),
            Role::Done(place) => pile(1.0, place),
            Role::Together(place) => {
                // With words beside them they keep to their place.
                let (large, small, apart) = match room.aside {
                    Some(_) => (0.86, 0.7, 0.34),
                    None => (0.78, 0.56, 0.24),
                };
                let size = [large, small, small][place.min(2)];
                let mut side = [0.0, 1.0, -1.0][place.min(2)] * apart;
                if scene.done.len() == 2 {
                    side -= (apart + (small - large) / 2.0) / 2.0;
                }
                let rect = Rect::around(
                    x + side * room.middle.w,
                    y,
                    room.middle.w * size,
                    room.middle.h * size,
                )
                .fitting(self.shape);
                (rect, 1.0, if place < 3 { 1.0 } else { 0.0 })
            }
            Role::Leaving { back } => {
                // Whole until it is past the edge: it leaves, it does not dissolve.
                let (w, h) = (self.w.target(), self.h.target());
                let (left, right) = (-w / 2.0 - 16.0, 2.0 * x + w / 2.0 + 16.0);
                let half = self.w.value() / 2.0;
                let gone = if back {
                    self.x.value() < -half
                } else {
                    self.x.value() > 2.0 * x + half
                };
                let to = if back { left } else { right };
                (
                    Rect::around(to, y, w, h),
                    self.weight.target(),
                    f32::from(!gone),
                )
            }
        }
    }

    fn rests(&self) -> bool {
        [&self.x, &self.y, &self.w, &self.h, &self.weight]
            .into_iter()
            .all(Spring::rests)
    }

    fn rect(&self) -> Rect {
        Rect::around(
            self.x.value(),
            self.y.value(),
            self.w.value(),
            self.h.value(),
        )
        .scaled(self.weight.value())
    }
}

/// A file's picture, or a plain one with what kind it is while there is none.
pub fn portrait(
    rect: Rect,
    corner: f32,
    seen: f32,
    picture: Option<&Picture>,
    // The sign of its kind, and how much of it is seen.
    (kind, sign): (Kind, f32),
    palette: &Palette,
    scale: f32,
) -> AnyElement {
    let seen = seen.clamp(0.0, 1.0);
    let place = rect.place().rounded(px(corner));
    let plain = if palette.contrast {
        palette.ground
    } else {
        super::theme::mix(palette.ground, palette.ink, 0.1)
    };
    let clear = picture.is_some_and(|picture| picture.clear);
    match picture.and_then(|picture| picture.at(rect.w * scale)) {
        Some(image) => place
            .opacity(seen)
            // What is transparent in it shows this, never the pictures behind.
            .when(clear, |place| place.bg(plain))
            .child(
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(corner)),
            )
            .into_any_element(),
        None => {
            let side = (rect.w.min(rect.h) * 0.36).clamp(12.0, 36.0);
            let shape = match kind {
                Kind::Video => Icon::Video,
                Kind::Image => Icon::Photo,
            };
            place
                .opacity(seen)
                .bg(plain)
                .when(palette.contrast, |place| {
                    place.border_1().border_color(palette.ink)
                })
                .flex()
                .items_center()
                .justify_center()
                .child(icon(shape, side, palette.soft).opacity(sign))
                .into_any_element()
        }
    }
}

/// The edge of a rounded rectangle, from the start of its top round to the right, as far as
/// `share` of the way.
pub fn outline(rect: Rect, corner: f32, width: f32, share: f32, color: Hsla) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let share = share.clamp(0.0, 1.0);
            if share <= 0.0 || color.a <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
                return;
            }
            let corner = corner.min(rect.w / 2.0).min(rect.h / 2.0);
            let (across, down) = (rect.w - 2.0 * corner, rect.h - 2.0 * corner);
            let bend = FRAC_PI_2 * corner;
            let mut left = (2.0 * (across + down) + 4.0 * bend) * share;
            let at = |x: f32, y: f32| {
                point(
                    bounds.origin.x + px(rect.x + x),
                    bounds.origin.y + px(rect.y + y),
                )
            };
            let mut path =
                PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..StrokeOptions::default()
                }));
            path.move_to(at(corner, 0.0));
            // Each side, then the corner after it, for as long as there is line left.
            let sides = [
                ((corner, 0.0), (1.0, 0.0), across),
                ((rect.w, corner), (0.0, 1.0), down),
                ((rect.w - corner, rect.h), (-1.0, 0.0), across),
                ((0.0, rect.h - corner), (0.0, -1.0), down),
            ];
            let corners = [
                ((rect.w - corner, corner), -FRAC_PI_2),
                ((rect.w - corner, rect.h - corner), 0.0),
                ((corner, rect.h - corner), FRAC_PI_2),
                ((corner, corner), PI),
            ];
            for (index, ((x, y), (dx, dy), length)) in sides.into_iter().enumerate() {
                let run = length.min(left);
                path.line_to(at(x + dx * run, y + dy * run));
                left -= run;
                if left <= 0.01 {
                    break;
                }
                if let Some(((x, y), from)) = corners.get(index).copied() {
                    let run = bend.min(left);
                    let to = from + run / corner;
                    path.arc_to(
                        point(px(corner), px(corner)),
                        px(0.0),
                        false,
                        true,
                        at(x + corner * to.cos(), y + corner * to.sin()),
                    );
                    left -= run;
                    if left <= 0.01 {
                        break;
                    }
                }
            }
            if share >= 1.0 {
                path.close();
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
