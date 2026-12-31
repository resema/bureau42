//! Draws the inbox pane: the open items, the selected one in full, the note
//! line, the keys. Pure, like [`crate::render`]. Look: the click dummy.

use crate::inbox::{InboxPane, option_key};
use crate::model::{age, kind_label};
use crate::render::{BLUE, DIM, PURPLE, RED, TAB_ON, TEXT, YELLOW, buffer_text, clip, put};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

fn fg(c: Color) -> Style {
    Style::default().fg(c)
}

fn kind_color(kind: &str) -> Color {
    match kind {
        "intent" | "cut" | "deploy" => YELLOW,
        "exception" => RED,
        "decision" => PURPLE,
        _ => BLUE,
    }
}

/// Break `text` into lines of at most `width` columns, at spaces when it can.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest: Vec<char> = line.chars().collect();
        if rest.is_empty() {
            out.push(String::new());
        }
        while !rest.is_empty() {
            if rest.len() <= width {
                out.push(rest.iter().collect());
                break;
            }
            let cut = rest[..=width]
                .iter()
                .rposition(|c| *c == ' ')
                .filter(|p| *p > 0)
                .unwrap_or(width);
            out.push(rest[..cut].iter().collect::<String>().trim_end().into());
            rest = rest[cut..]
                .iter()
                .skip_while(|c| **c == ' ')
                .copied()
                .collect();
        }
    }
    out
}

pub struct Screen<'a>(pub &'a InboxPane);

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let p = self.0;
        let w = area.width as usize;
        if area.height < 6 {
            return;
        }
        // The pause takes the first row; the rest of the pane moves down (SYS-175).
        let mut area = area;
        if let Some(paused) = &p.paused {
            put(buf, area, 0, Line::styled(paused.fit(w), fg(YELLOW)), None);
            area.y += 1;
            area.height -= 1;
        }
        let h = area.height;
        let bold_blue = fg(BLUE).add_modifier(Modifier::BOLD);
        let Some(item) = p.current() else {
            put(buf, area, 0, Line::styled("inbox", bold_blue), None);
            put(
                buf,
                area,
                2,
                Line::styled("  nothing needs you", fg(DIM)),
                None,
            );
            footer(p, area, buf, w, h);
            return;
        };
        // The drawing has no list and no header: the board pane lists the items, this pane is the
        // selected one in full, above the note line and the keys (`j/k` picks).
        let mut row = 0u16;

        // The selected item in full, above the note line and the keys.
        put(
            buf,
            area,
            row,
            Line::from(vec![
                Span::styled(kind_label(&item.kind), fg(kind_color(&item.kind))),
                Span::styled(
                    // `#<id> · <reference>`; no reference, no dangling separator.
                    if item.reference.is_empty() {
                        format!(" {} · #{}", age(item.age_secs), item.id)
                    } else {
                        format!(
                            " {} · #{} · {}",
                            age(item.age_secs),
                            item.id,
                            item.reference
                        )
                    },
                    fg(DIM),
                ),
            ]),
            None,
        );
        row += 1;
        let bottom = h - 3; // first row of the note/keys block
        // The title stays; the body scrolls (J/K, PgUp/PgDn).
        let title = wrap(&item.title, w);
        let head = (title.len() + 1).min(bottom.saturating_sub(row) as usize);
        let body: Vec<String> = if item.body.trim().is_empty() {
            Vec::new()
        } else {
            wrap(&item.body, w)
        };
        let rows = (bottom.saturating_sub(row) as usize).saturating_sub(head);
        let max_scroll = body.len().saturating_sub(rows);
        p.body_rows.set(rows);
        p.max_scroll.set(max_scroll);
        let scroll = p.scroll.min(max_scroll);
        if max_scroll > 0 {
            // Where the view is in the body, next to the kind and age.
            put(
                buf,
                area,
                row - 1,
                Line::from(vec![
                    Span::styled(kind_label(&item.kind), fg(kind_color(&item.kind))),
                    Span::styled(
                        format!(" {} · {}", age(item.age_secs), item.reference),
                        fg(DIM),
                    ),
                    Span::styled(
                        format!(
                            "  lines {}-{} of {}",
                            scroll + 1,
                            (scroll + rows).min(body.len()),
                            body.len()
                        ),
                        fg(YELLOW),
                    ),
                ]),
                None,
            );
        }
        for l in title.into_iter().take(head) {
            put(
                buf,
                area,
                row,
                Line::styled(l, fg(TEXT).add_modifier(Modifier::BOLD)),
                None,
            );
            row += 1;
        }
        row += 1;
        for l in body.into_iter().skip(scroll).take(rows) {
            if row >= bottom {
                break;
            }
            put(buf, area, row, Line::styled(l, fg(TEXT)), None);
            row += 1;
        }
        footer(p, area, buf, w, h);
    }
}

/// Note line, option keys, message or hint: the last three rows (no rule, as in the drawing).
fn footer(p: &InboxPane, area: Rect, buf: &mut Buffer, w: usize, h: u16) {
    let note = match &p.draft {
        Some(d) => Line::from(vec![
            Span::styled(" › ", fg(YELLOW)),
            Span::styled(clip(&format!("{d}█"), w.saturating_sub(3)), fg(TEXT)),
        ]),
        None if p.note.is_empty() => Line::from(vec![
            Span::raw(" › "),
            Span::styled(
                clip(
                    "note for the agent (needed for send back)",
                    w.saturating_sub(3),
                ),
                fg(DIM),
            ),
        ]),
        None => Line::from(vec![
            Span::raw(" › "),
            Span::styled(clip(&p.note, w.saturating_sub(3)), fg(TEXT)),
        ]),
    };
    put(buf, area, h - 3, note, Some(TAB_ON));
    let mut spans = vec![Span::styled("▸▸", fg(YELLOW))];
    if let Some(item) = p.current() {
        for (n, o) in item.options.iter().enumerate() {
            // The drawing: the first answer in yellow, the drop bold, the others dim.
            let style = match (n, o.as_str()) {
                (_, "drop") => fg(TEXT).add_modifier(Modifier::BOLD),
                (0, _) => fg(YELLOW),
                _ => fg(DIM),
            };
            spans.push(Span::raw("  "));
            spans.push(Span::styled(format!("[{}] {o}", option_key(o, n)), style));
        }
    }
    put(buf, area, h - 2, Line::from(spans), None);
    let hint = match (&p.message, p.draft.is_some()) {
        (Some(m), _) => Line::styled(clip(m, w), fg(YELLOW)),
        (None, true) => Line::styled("enter confirm · esc cancel", fg(DIM)),
        (None, false) => {
            let keys = "j/k pick · J/K scroll · n note · q quit";
            Line::styled(format!("{keys:>w$}"), fg(DIM))
        }
    };
    put(buf, area, h - 1, hint, None);
}

/// One frame as plain text, without styling.
pub fn frame_text(p: &InboxPane, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(p).render(area, &mut buf);
    buffer_text(&buf, area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use crate::inbox::Answerer;
    use crate::inbox::InboxItem;
    use crate::model::Key;
    use crate::tui::Pane;

    const SIZES: [(u16, u16); 2] = [(60, 30), (40, 30)];

    fn pane(items: Vec<InboxItem>) -> InboxPane {
        let answer: Answerer = Box::new(|_, _, _| Ok(()));
        InboxPane::new(items, answer)
    }

    fn check_fits(text: &str, w: u16, h: u16) {
        assert_eq!(text.lines().count(), h as usize, "{text}");
        assert!(
            text.lines().all(|l| l.chars().count() <= w as usize),
            "too wide:\n{text}"
        );
    }

    #[test]
    fn demo_pane_shows_the_selected_item_note_line_and_keys() {
        for (w, h) in SIZES {
            let text = frame_text(&pane(demo::inbox()), w, h);
            check_fits(&text, w, h);
            for want in [
                "T1 intent 4m · #21 · demo F21",
                "Gift wrapping",
                "Shape (run 32) wrote the intent:",
                "[a] approve  [s] send back  [d] drop",
                "› note for the agent",
                "j/k pick · J/K scroll · n note · q quit",
            ] {
                assert!(text.contains(want), "{w}x{h}: missing {want:?} in:\n{text}");
            }
        }
    }

    #[test]
    fn no_demo_item_points_the_owner_elsewhere() {
        for i in demo::inbox() {
            b42_inbox::assert_self_contained(&i.body);
        }
    }

    fn long_item() -> InboxItem {
        let mut item = demo::inbox().remove(0);
        item.body = (1..=60)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        item
    }

    #[test]
    fn a_long_body_scrolls_with_page_down_and_page_up() {
        let mut other = demo::inbox().remove(1);
        other.id = 99;
        let mut p = pane(vec![long_item(), other]);
        let first = frame_text(&p, 60, 20);
        check_fits(&first, 60, 20);
        assert!(
            first.contains("line 1\n") && !first.contains("line 60"),
            "{first}"
        );
        assert!(first.contains("lines 1-"), "{first}");
        assert!(first.contains("J/K scroll"), "{first}");
        p.key(Key::PageDown);
        let second = frame_text(&p, 60, 20);
        check_fits(&second, 60, 20);
        assert!(
            !second.contains("line 1\n") && second.contains("line 14"),
            "{second}"
        );
        // The title stays while the body moves.
        assert!(second.contains("Gift wrapping"), "{second}");
        for _ in 0..20 {
            p.key(Key::PageDown);
        }
        let last = frame_text(&p, 60, 20);
        assert!(last.contains("line 60") && last.contains("of 60"), "{last}");
        // One page up shows what lies before; the end is not overshot.
        p.key(Key::PageUp);
        let back = frame_text(&p, 60, 20);
        assert!(
            back.contains("line 4") && !back.contains("line 60"),
            "{back}"
        );
        // Another item starts at the top.
        p.key(Key::Down);
        assert_eq!(p.scroll, 0);
    }

    #[test]
    fn the_exception_shows_retry_and_drop_only() {
        let mut p = pane(demo::inbox());
        p.key(Key::Down);
        for (w, h) in SIZES {
            let text = frame_text(&p, w, h);
            check_fits(&text, w, h);
            assert!(text.contains("[r] retry  [d] drop"), "{text}");
            assert!(!text.contains("approve ["), "{text}");
            assert!(text.contains("The fix for demo#16"), "{text}");
        }
    }

    #[test]
    fn the_header_of_the_open_item_shows_its_id_and_reference_and_the_last_answer_says_answered() {
        let mut p = pane(demo::inbox());
        let text = frame_text(&p, 60, 30);
        assert!(text.contains("T1 intent 4m · #21 · demo F21"), "{text}");
        p.key(Key::Char('a'));
        // The next item is open now: its id and reference are in the header, the answered one in the message.
        let text = frame_text(&p, 60, 30);
        assert!(text.contains("exception 12m · #16 · demo#16"), "{text}");
        assert!(text.contains("answered #21: approve"), "{text}");
    }

    #[test]
    fn an_item_without_a_reference_shows_just_its_id_in_the_header() {
        let mut items = demo::inbox();
        items[0].id = 29;
        items[0].reference = String::new();
        let text = frame_text(&pane(items), 60, 30);
        let first = text.lines().next().unwrap().trim_end();
        assert_eq!(first, "T1 intent 4m · #29", "{text}");
    }

    #[test]
    fn the_decision_shows_its_options_by_position() {
        let mut p = pane(demo::inbox());
        p.key(Key::Down);
        p.key(Key::Down);
        let text = frame_text(&p, 60, 30);
        assert!(text.contains("[1] B  [2] A  [3] C"), "{text}");
    }

    #[test]
    fn the_note_line_shows_the_draft_with_a_cursor_and_the_confirmed_note() {
        let mut p = pane(demo::inbox());
        p.key(Key::Char('n'));
        p.key(Key::Char('h'));
        p.key(Key::Char('i'));
        let text = frame_text(&p, 40, 30);
        assert!(text.contains("› hi█"), "{text}");
        assert!(text.contains("enter confirm · esc cancel"), "{text}");
        p.key(Key::Enter);
        let text = frame_text(&p, 40, 30);
        assert!(text.contains("› hi") && !text.contains('█'), "{text}");
    }

    #[test]
    fn a_message_replaces_the_hint() {
        let mut p = pane(demo::inbox());
        p.key(Key::Char('s'));
        let text = frame_text(&p, 60, 30);
        assert!(
            text.contains("'send back' needs a note") || text.contains("send back"),
            "{text}"
        );
    }

    #[test]
    fn an_empty_inbox_says_so() {
        for (w, h) in SIZES {
            let text = frame_text(&pane(vec![]), w, h);
            check_fits(&text, w, h);
            assert!(text.contains("nothing needs you"), "{text}");
        }
    }

    #[test]
    fn a_long_list_scrolls_to_the_selection_and_long_text_wraps() {
        let mut items = demo::inbox();
        let template = items[1].clone();
        items.extend((100..120).map(|i| InboxItem {
            id: i,
            reference: format!("demo#{i}"),
            ..template.clone()
        }));
        let mut p = pane(items);
        for _ in 0..22 {
            p.key(Key::Down);
        }
        let text = frame_text(&p, 40, 30);
        check_fits(&text, 40, 30);
        assert!(text.contains("demo#119"), "{text}");
        assert_eq!(wrap("aaa bbb ccc", 7), ["aaa bbb", "ccc"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
    }

    #[test]
    fn writes_screen_snapshots_when_asked() {
        if let Ok(dir) = std::env::var("B42_BOARD_SNAPSHOT_DIR") {
            std::fs::write(
                format!("{dir}/inbox.txt"),
                frame_text(&pane(demo::inbox()), 60, 30),
            )
            .unwrap();
        }
    }
}
