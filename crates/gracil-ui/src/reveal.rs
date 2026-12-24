//! Unfolds something in place and folds it away again: the list under the ring (ADR 0056). It
//! grows from nothing to its full height while its contents come out from under the line above
//! and fade in, and does the same backwards when closed, so nothing jumps.
//!
//! The app supplies the same progress to the list and the focus above it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Background, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};

/// How far the contents travel as they come out, in logical pixels.
const SLIDE: f32 = 10.0;

pub struct Reveal<'a, Message> {
    content: Element<'a, Message>,
    shown: f32,
    open: bool,
}

/// Clips and fades `content` to the current height of the drawer.
pub fn reveal<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    shown: f32,
    open: bool,
) -> Reveal<'a, Message> {
    Reveal {
        content: content.into(),
        shown,
        open,
    }
}

/// The part of `shown` to use for the slide and the fade: settles quickly near the end, so the
/// contents are still once the space is.
fn eased(shown: f32) -> f32 {
    1.0 - (1.0 - shown.clamp(0.0, 1.0)).powi(2)
}

/// The cursor, but only where the visible part is: the folded-away rest must not be hovered or
/// clicked through what lies below it.
fn inside(cursor: mouse::Cursor, bounds: Rectangle) -> mouse::Cursor {
    if cursor.is_over(bounds) {
        cursor
    } else {
        mouse::Cursor::Unavailable
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Reveal<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(self.content.as_widget().size().width, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let full = content.size();
        let content = content.move_to((0.0, -SLIDE * (1.0 - eased(self.shown))));
        layout::Node::with_children(
            Size::new(full.width, full.height * self.shown),
            vec![content],
        )
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if !self.open {
            return;
        }
        let Some(content) = layout.children().next() else {
            return;
        };
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            content,
            inside(cursor, layout.bounds()),
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let shown = self.shown;
        let bounds = layout.bounds();
        let Some(content) = layout.children().next() else {
            return;
        };
        if shown <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        renderer.with_layer(bounds, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                content,
                inside(cursor, bounds),
                viewport,
            );
            // Fading in: the window's own background over the contents, thinning to nothing.
            let veil = 1.0 - eased(shown);
            if veil > 0.0 {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        ..renderer::Quad::default()
                    },
                    Background::Color(theme.palette().background.scale_alpha(veil)),
                );
            }
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if !self.open {
            return mouse::Interaction::None;
        }
        let Some(content) = layout.children().next() else {
            return mouse::Interaction::None;
        };
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            content,
            inside(cursor, layout.bounds()),
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if self.open
            && let Some(content) = layout.children().next()
        {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                content,
                renderer,
                operation,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        // Tooltips and the like only once it is fully out.
        if !self.open || self.shown < 1.0 {
            return None;
        }
        let content = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            content,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Reveal<'a, Message>> for Element<'a, Message> {
    fn from(reveal: Reveal<'a, Message>) -> Self {
        Element::new(reveal)
    }
}

#[cfg(test)]
mod tests {
    use super::eased;

    #[test]
    fn the_slide_and_fade_settle_before_the_space_does() {
        assert_eq!(eased(0.0), 0.0);
        assert_eq!(eased(1.0), 1.0);
        assert!(eased(0.5) > 0.5);
        assert!(eased(0.9) > 0.98);
    }
}
