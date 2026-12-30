//! #233: the status line says that the seven day window holds, and until when.

use b42_board::cost::line;
use b42_store::usage::{Limit, PlanWindow};

#[test]
fn issue233_the_cost_line_names_the_seven_day_window_and_its_reset() {
    let mut w = PlanWindow::read(0.0, 2.5, 2.0, Some("18:20".to_owned()));
    w.limit = 0.95;
    w.seven_day = Some(Limit {
        pct: 96.0,
        frees_at: "Mon 13:00".to_owned(),
    });
    let text = line(0.0, 0.0, &w);
    let lower = text.to_lowercase();
    assert!(text.contains("runs wait"), "{text}");
    // The wording is not fixed: any of the usual names of the window.
    assert!(
        ["seven day", "seven-day", "7 day", "7-day", "7 d", "week"]
            .iter()
            .any(|name| lower.contains(name)),
        "{text}"
    );
    assert!(text.contains("Mon 13:00"), "{text}");
}
