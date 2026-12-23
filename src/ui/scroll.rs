//! Scrolling to a widget by its measured position instead of an estimate.

use iced::advanced::widget::operation::{self, Outcome, Scrollable};
use iced::advanced::widget::{operate, Id, Operation};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Rectangle, Task, Vector};

/// Scrolls so that the container `target` sits in the upper part of `scrollable`.
pub fn reveal<T: Send + 'static>(scrollable: Id, target: Id) -> Task<T> {
    operate(Reveal { scrollable, target, view: None, line: None })
}

struct Reveal {
    scrollable: Id,
    target: Id,
    view: Option<Rectangle>,
    line: Option<Rectangle>,
}

impl<T: Send + 'static> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.target) {
            self.line = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.scrollable) {
            self.view = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<T> {
        let (Some(view), Some(line)) = (self.view, self.line) else {
            return Outcome::None;
        };
        let offset = AbsoluteOffset { x: None, y: Some(offset_for(view, line)) };
        Outcome::Chain(Box::new(operation::scrollable::scroll_to(self.scrollable.clone(), offset)))
    }
}

fn offset_for(view: Rectangle, line: Rectangle) -> f32 {
    let above = (view.height - line.height).max(0.0) * 0.35;
    (line.y - view.y - above).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_end_up_in_the_upper_part() {
        let rect = |y, height| Rectangle { x: 0.0, y, width: 100.0, height };
        let view = rect(50.0, 540.0);
        assert_eq!(offset_for(view, rect(1050.0, 40.0)), 825.0);
        // The first lines need no scrolling, and a huge line starts at the top.
        assert_eq!(offset_for(view, rect(60.0, 40.0)), 0.0);
        assert_eq!(offset_for(view, rect(150.0, 900.0)), 100.0);
    }
}
