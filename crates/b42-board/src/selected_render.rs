//! Draws the pane `plan-selected`: the feature selected on the roadmap.

use crate::plan::PlanApp;
use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};

pub struct Screen<'a>(pub &'a PlanApp);

impl Widget for Screen<'_> {
    fn render(self, _area: Rect, _buf: &mut Buffer) {
        todo!()
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(_app: &PlanApp, _width: u16, _height: u16) -> String {
    todo!()
}
