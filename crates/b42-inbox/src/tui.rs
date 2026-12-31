//! The Inbox as a terminal UI (ratatui + crossterm).

use crate::store::{self, AnswerError, Item};
use b42_store::pause;
use ratatui::{
    Terminal,
    buffer::Buffer,
    crossterm::{
        event::{self, Event, KeyCode, KeyEventKind},
        execute,
        terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
    },
    layout::Rect,
    prelude::CrosstermBackend,
    style::{Modifier, Style},
    widgets::{Paragraph, Widget},
};
use sqlx::PgPool;
use std::time::Duration;

const FOOTER_LIST: &str = "j/k move · enter answer · q quit";
const FOOTER_OPTIONS: &str = "j/k move · enter choose · esc back";

/// What the screen shows.
pub struct State {
    pub items: Vec<Item>,
    pub selected: usize,
    /// `Some(i)`: choosing option `i` of the selected item.
    pub option: Option<usize>,
    pub message: String,
    /// The line above the items while bureau42 is paused.
    pub pause: Option<String>,
}

impl State {
    pub fn new(items: Vec<Item>) -> State {
        State {
            items,
            selected: 0,
            option: None,
            message: String::new(),
            pause: None,
        }
    }

    fn set_items(&mut self, items: Vec<Item>) {
        self.items = items;
        self.selected = self.selected.min(self.items.len().saturating_sub(1));
        self.option = None;
    }
}

struct Screen<'a>(&'a State);

fn put(buf: &mut Buffer, area: Rect, row: u16, text: &str, style: Style) {
    if row < area.height {
        let line = Rect::new(area.x, area.y + row, area.width, 1);
        Paragraph::new(text.to_string())
            .style(style)
            .render(line, buf);
    }
}

/// Keep `selected` inside a window of `rows` lines.
fn window_start(selected: usize, rows: usize) -> usize {
    if rows == 0 {
        0
    } else {
        (selected + 1).saturating_sub(rows)
    }
}

impl Widget for Screen<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let s = self.0;
        if area.height < 3 {
            return;
        }
        let bold = Style::default().add_modifier(Modifier::BOLD);
        let marked = Style::default().add_modifier(Modifier::REVERSED);
        put(
            buf,
            area,
            0,
            &format!("Inbox — {} open", s.items.len()),
            bold,
        );
        let footer = if s.option.is_some() {
            FOOTER_OPTIONS
        } else {
            FOOTER_LIST
        };
        put(buf, area, area.height - 1, footer, Style::default());
        let mut first_row = 1u16;
        if let Some(line) = &s.pause {
            // One row: what is wider than the pane is cut.
            put(buf, area, first_row, line, bold);
            first_row += 1;
        }
        // The rows between what is above the items and the footer.
        let rows = (area.height - 1 - first_row) as usize;
        if rows == 0 {
            return;
        }
        match (s.items.get(s.selected), s.option) {
            (None, _) => put(buf, area, first_row, "Nothing needs you.", Style::default()),
            (Some(item), Some(opt)) => {
                put(
                    buf,
                    area,
                    first_row,
                    &format!("#{} [{}] {}", item.id, item.kind, item.title),
                    bold,
                );
                let mut row = first_row + 1;
                for line in item
                    .body
                    .lines()
                    .take(rows.saturating_sub(item.options.len() + 1))
                {
                    put(buf, area, row, line, Style::default());
                    row += 1;
                }
                for (n, o) in item.options.iter().enumerate() {
                    let on = n == opt;
                    let text = format!("{}{o}", if on { "> " } else { "  " });
                    put(
                        buf,
                        area,
                        row,
                        &text,
                        if on { marked } else { Style::default() },
                    );
                    row += 1;
                }
            }
            (Some(_), None) => {
                let start = window_start(s.selected, rows);
                for (n, item) in s.items.iter().enumerate().skip(start).take(rows) {
                    let on = n == s.selected;
                    let text = format!(
                        "{}#{} [{}] {} {}",
                        if on { "> " } else { "  " },
                        item.id,
                        item.kind,
                        item.subject,
                        item.title
                    );
                    let row = first_row + (n - start) as u16;
                    put(
                        buf,
                        area,
                        row,
                        &text,
                        if on { marked } else { Style::default() },
                    );
                }
                if !s.message.is_empty() && rows > s.items.len() {
                    put(buf, area, area.height - 2, &s.message, Style::default());
                }
            }
        }
    }
}

/// One frame as plain text, without styling.
pub fn frame_text(state: &State, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    Screen(state).render(area, &mut buf);
    let mut lines = Vec::new();
    for y in 0..height {
        let line: String = (0..width)
            .map(|x| buf[(x, y)].symbol().to_string())
            .collect();
        lines.push(line.trim_end().to_string());
    }
    lines.join("\n") + "\n"
}

/// The open items and the pause, as they are now.
async fn load(pool: &PgPool) -> anyhow::Result<State> {
    let mut state = State::new(store::list(pool, false).await?);
    state.pause = pause::current(pool).await?.map(|p| p.text());
    Ok(state)
}

/// Print the first frame and return (for tests).
pub async fn render_once(pool: &PgPool, width: u16, height: u16) -> anyhow::Result<String> {
    Ok(frame_text(&load(pool).await?, width, height))
}

/// Run the interactive UI until `q`.
pub async fn run(pool: &PgPool) -> anyhow::Result<()> {
    let mut state = load(pool).await?;
    enable_raw_mode()?;
    execute!(std::io::stdout(), EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    let result = event_loop(pool, &mut terminal, &mut state).await;
    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen)?;
    result
}

async fn event_loop(
    pool: &PgPool,
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    state: &mut State,
) -> anyhow::Result<()> {
    loop {
        terminal.draw(|f| f.render_widget(Screen(state), f.area()))?;
        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        let down = matches!(key.code, KeyCode::Char('j') | KeyCode::Down);
        let up = matches!(key.code, KeyCode::Char('k') | KeyCode::Up);
        match (state.option, key.code) {
            (None, KeyCode::Char('q') | KeyCode::Esc) => return Ok(()),
            (None, _) if down => {
                state.selected = (state.selected + 1).min(state.items.len().saturating_sub(1));
            }
            (None, _) if up => state.selected = state.selected.saturating_sub(1),
            (None, KeyCode::Enter) if !state.items.is_empty() => {
                state.message.clear();
                state.option = Some(0);
            }
            (Some(_), KeyCode::Esc | KeyCode::Char('q')) => state.option = None,
            (Some(o), _) if down => {
                let n = state.items[state.selected].options.len();
                state.option = Some((o + 1).min(n.saturating_sub(1)));
            }
            (Some(o), _) if up => state.option = Some(o.saturating_sub(1)),
            (Some(o), KeyCode::Enter) => {
                let item = &state.items[state.selected];
                let (id, choice) = (item.id, item.options[o].clone());
                state.message = match store::answer(pool, id, &choice, None).await {
                    Ok(()) => format!("#{id}: {choice}"),
                    Err(AnswerError::NoteRequired) => {
                        format!(
                            "#{id}: '{choice}' needs a note: b42 inbox answer {id} '{choice}' --note \"...\""
                        )
                    }
                    Err(AnswerError::AlreadyAnswered) => format!("#{id} was already answered"),
                    Err(e) => format!("#{id}: {e:?}"),
                };
                state.set_items(store::list(pool, false).await?);
                state.pause = pause::current(pool).await?.map(|p| p.text());
            }
            _ => {}
        }
    }
}
