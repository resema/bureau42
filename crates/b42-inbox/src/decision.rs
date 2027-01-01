//! Decision items (U10, UI design Q6 B): the open questions of a decision
//! document, and the rewrite that records the owner's answer in it. Pure text
//! in, text out; the GitHub and database side is in `b42-wire`.
//!
//! A question is a heading `### Q<n>: <question>`. It is decided when the
//! heading ends with `Decided: <X>`. Its options are the rows of the table
//! under it (`| Option | Means |`); a row's first cell starts with the option's
//! letter (`B. Act on your yes`), and the recommended option is the bold row.

/// One option row of a question.
#[derive(Debug, Clone, PartialEq)]
pub struct DecisionOption {
    /// `B`
    pub letter: String,
    /// The first cell after the letter, without bold: `Act on your yes`.
    pub label: String,
    /// The second cell.
    pub means: String,
    /// The row is bold in the document.
    pub recommended: bool,
}

/// A `### Q<n>: ...` section.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// `Q2`
    pub id: String,
    /// The heading text after `Q2: `, without `Decided: ..`.
    pub text: String,
    /// `Some("B")` when the heading ends with `Decided: B`.
    pub decided: Option<String>,
    /// In document order.
    pub options: Vec<DecisionOption>,
    /// The text of the section outside its option table: what comes before the table and
    /// any paragraph after it, up to the next heading. Blank-line runs collapsed.
    pub context: String,
}

impl Question {
    pub fn is_open(&self) -> bool {
        self.decided.is_none()
    }

    /// The options with the recommended ones first, document order otherwise.
    pub fn options_recommended_first(&self) -> Vec<&DecisionOption> {
        let (mut first, rest): (Vec<_>, Vec<_>) = self.options.iter().partition(|o| o.recommended);
        first.extend(rest);
        first
    }
}

const DECIDED: &str = " Decided: ";

/// `### Q2: text` -> (`Q2`, `text`).
fn heading(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("### Q")?;
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let text = rest[digits..].strip_prefix(':')?;
    Some((format!("Q{}", &rest[..digits]), text.trim().to_owned()))
}

fn is_heading(line: &str) -> bool {
    line.starts_with('#')
}

/// The cells of a table row, trimmed; `None` for a line that is not a row.
fn cells(line: &str) -> Option<Vec<&str>> {
    let t = line.trim();
    let t = t.strip_prefix('|')?;
    let t = t.strip_suffix('|').unwrap_or(t);
    Some(t.split('|').map(str::trim).collect())
}

fn is_separator(cells: &[&str]) -> bool {
    cells
        .iter()
        .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'))
}

/// `**B. Act (decided)**` -> (`B. Act (decided)`, true).
fn unbold(cell: &str) -> (&str, bool) {
    match cell
        .strip_prefix("**")
        .and_then(|c| c.strip_suffix("**"))
        .filter(|c| !c.is_empty())
    {
        Some(inner) => (inner, true),
        None => (cell, false),
    }
}

/// `B. Act` -> (`B`, `Act`): a letter (or short token) before the first `. `.
fn split_letter(text: &str) -> Option<(&str, &str)> {
    let (letter, label) = text.split_once(". ")?;
    let ok = !letter.is_empty()
        && letter.len() <= 3
        && letter.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then_some((letter, label.trim()))
}

fn parse_option(line: &str) -> Option<DecisionOption> {
    let cells = cells(line)?;
    if cells.len() < 2 || is_separator(&cells) {
        return None;
    }
    let (text, recommended) = unbold(cells[0]);
    let (letter, label) = split_letter(text)?;
    Some(DecisionOption {
        letter: letter.to_owned(),
        label: label.to_owned(),
        means: cells[1..].join(" | "),
        recommended,
    })
}

/// All `### Q<n>:` sections of a document, decided or open.
pub fn parse(doc: &str) -> Vec<Question> {
    let mut out: Vec<Question> = Vec::new();
    let mut current: Option<Question> = None;
    for line in doc.lines() {
        if is_heading(line) {
            out.extend(current.take());
            if let Some((id, rest)) = heading(line) {
                let (text, decided) = match rest.rfind(DECIDED) {
                    Some(i) => (
                        rest[..i].trim().to_owned(),
                        Some(rest[i + DECIDED.len()..].trim().to_owned()),
                    ),
                    None => (rest, None),
                };
                current = Some(Question {
                    id,
                    text,
                    decided,
                    options: Vec::new(),
                    context: String::new(),
                });
            }
        } else if let Some(q) = current.as_mut() {
            if let Some(o) = parse_option(line) {
                q.options.push(o);
            } else if cells(line).is_none() {
                // Text outside the table; a table's header and separator rows are cells.
                let t = line.trim_end();
                if !(t.is_empty() && (q.context.is_empty() || q.context.ends_with("\n\n"))) {
                    q.context.push_str(t);
                    q.context.push('\n');
                }
            }
        }
    }
    out.extend(current);
    for q in &mut out {
        q.context = q.context.trim().to_owned();
    }
    out
}

/// Why an answer cannot be written into the document.
#[derive(Debug, PartialEq)]
pub enum RewriteError {
    NoSuchQuestion,
    /// The heading already has `Decided:`.
    AlreadyDecided(String),
    NoSuchOption,
}

impl std::fmt::Display for RewriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RewriteError::NoSuchQuestion => f.write_str("the question is not in the document"),
            RewriteError::AlreadyDecided(x) => write!(f, "the question is already decided: {x}"),
            RewriteError::NoSuchOption => f.write_str("the option is not in the question's table"),
        }
    }
}

impl std::error::Error for RewriteError {}

/// Open the decided question `q_id` again (F179 undo), so that the document reads as before
/// the answer; `recommended` is the letter of the row that was bold then. An open question
/// stays as it is.
pub fn reopen(doc: &str, q_id: &str, recommended: Option<&str>) -> Result<String, RewriteError> {
    let mut lines: Vec<String> = doc.split('\n').map(str::to_owned).collect();
    let (start, end) = section(&lines, q_id)?;
    let Some(decided) = lines[start].rfind(DECIDED) else {
        return Ok(doc.to_owned());
    };
    lines[start].truncate(decided);
    if let Some(i) = line_under_table(&lines, start, end)
        && (unconfirmed_line(&lines[i]).is_some() || lines[i].starts_with("Owner's note ("))
    {
        remove_added(&mut lines, i);
    }
    // `take`, not a slice: the section may have lost lines just now.
    for line in lines.iter_mut().take(end).skip(start + 1) {
        let Some(cs) = cells(line) else {
            continue;
        };
        let (inner, bold) = unbold(cs[0]);
        let Some(plain) = inner.strip_suffix(" (decided)").filter(|_| bold) else {
            continue;
        };
        let was_bold = split_letter(plain).is_some_and(|(l, _)| recommended == Some(l));
        let first = if was_bold {
            format!("**{plain}**")
        } else {
            plain.to_owned()
        };
        let mut new_cells = vec![first];
        new_cells.extend(cs[1..].iter().map(|c| (*c).to_owned()));
        *line = format!("| {} |", new_cells.join(" | "));
    }
    Ok(lines.join("\n"))
}

/// Remove the unconfirmed mark of `q_id` (F179 keep), so that the document reads as if the
/// owner had given the answer. A document without the mark stays as it is.
pub fn confirm(doc: &str, q_id: &str) -> Result<String, RewriteError> {
    let mut lines: Vec<String> = doc.split('\n').map(str::to_owned).collect();
    let (start, end) = section(&lines, q_id)?;
    let Some(i) = line_under_table(&lines, start, end) else {
        return Ok(doc.to_owned());
    };
    let Some((date, by)) = unconfirmed_line(&lines[i]) else {
        return Ok(doc.to_owned());
    };
    // bureau42's words hold no `: `, so what follows one is the note.
    match by.split_once(": ") {
        Some((_, note)) => lines[i] = format!("Owner's note ({date}): {note}"),
        None => remove_added(&mut lines, i),
    }
    Ok(lines.join("\n"))
}

/// The heading line of `q_id` and the end of its section.
fn section(lines: &[String], q_id: &str) -> Result<(usize, usize), RewriteError> {
    let start = lines
        .iter()
        .position(|l| heading(l).is_some_and(|(id, _)| id == q_id))
        .ok_or(RewriteError::NoSuchQuestion)?;
    let end = lines[start + 1..]
        .iter()
        .position(|l| is_heading(l))
        .map_or(lines.len(), |i| start + 1 + i);
    Ok((start, end))
}

/// The first line with text after the section's table: where [`decide_as`] writes.
fn line_under_table(lines: &[String], start: usize, end: usize) -> Option<usize> {
    let table = (start + 1..end).find(|&i| cells(&lines[i]).is_some())?;
    let after = (table..end).find(|&i| cells(&lines[i]).is_none())?;
    (after..end).find(|&i| !lines[i].trim().is_empty())
}

/// `ASSUMPTION (<date>): decided by <rest>` -> (`<date>`, `<rest>`).
fn unconfirmed_line(line: &str) -> Option<(&str, &str)> {
    line.strip_prefix("ASSUMPTION (")?
        .split_once("): decided by ")
}

/// Remove the added line `i` with the blank line added before it.
fn remove_added(lines: &mut Vec<String>, i: usize) {
    let blank_before = i > 0 && lines[i - 1].trim().is_empty();
    lines.drain(i - usize::from(blank_before)..=i);
}

/// Record `letter` as the decision of `q_id`: the heading gets ` Decided: X`,
/// the chosen row gets ` (decided)` inside its bold, and a note goes in a line
/// under the table, `Owner's note (<date>): ...`. Everything else stays byte
/// for byte.
pub fn decide(
    doc: &str,
    q_id: &str,
    letter: &str,
    note: Option<&str>,
    date: &str,
) -> Result<String, RewriteError> {
    decide_as(doc, q_id, letter, note, date, None)
}

/// [`decide`], where `unconfirmed` names bureau42 as the author of a decision the owner has
/// not kept (F179): the line under the table starts with `ASSUMPTION`, names them, and is
/// written also without a note.
pub fn decide_as(
    doc: &str,
    q_id: &str,
    letter: &str,
    note: Option<&str>,
    date: &str,
    unconfirmed: Option<&str>,
) -> Result<String, RewriteError> {
    let mut lines: Vec<String> = doc.split('\n').map(str::to_owned).collect();
    let start = lines
        .iter()
        .position(|l| heading(l).is_some_and(|(id, _)| id == q_id))
        .ok_or(RewriteError::NoSuchQuestion)?;
    let (_, text) = heading(&lines[start]).unwrap_or_default();
    if let Some(i) = text.rfind(DECIDED) {
        return Err(RewriteError::AlreadyDecided(
            text[i + DECIDED.len()..].trim().to_owned(),
        ));
    }
    let end = lines[start + 1..]
        .iter()
        .position(|l| is_heading(l))
        .map_or(lines.len(), |i| start + 1 + i);

    // The chosen row, and the end of the table (one past its last row).
    let mut row = None;
    let mut table_end = None;
    for (i, line) in lines.iter().enumerate().take(end).skip(start + 1) {
        if cells(line).is_some() {
            table_end = Some(i + 1);
            if parse_option(line).is_some_and(|o| o.letter == letter) {
                row = Some(i);
            }
        } else if table_end.is_some() {
            break;
        }
    }
    let (row, table_end) = row.zip(table_end).ok_or(RewriteError::NoSuchOption)?;

    let cs = cells(&lines[row]).unwrap_or_default();
    let (inner, _) = unbold(cs[0]);
    let mut new_cells = vec![format!("**{inner} (decided)**")];
    new_cells.extend(cs[1..].iter().map(|c| (*c).to_owned()));
    lines[row] = format!("| {} |", new_cells.join(" | "));

    let note = note
        .map(|n| n.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|n| !n.is_empty());
    let under = match (unconfirmed, note) {
        (Some(by), Some(note)) => Some(format!("ASSUMPTION ({date}): decided by {by}: {note}")),
        (Some(by), None) => Some(format!("ASSUMPTION ({date}): decided by {by}")),
        (None, note) => note.map(|n| format!("Owner's note ({date}): {n}")),
    };
    if let Some(under) = under {
        let next_blank = lines.get(table_end).is_none_or(|l| l.trim().is_empty());
        let mut add = vec![String::new(), under];
        if !next_blank {
            add.push(String::new());
        }
        lines.splice(table_end..table_end, add);
    }
    lines[start] = format!("{}{DECIDED}{letter}", lines[start].trim_end());
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# Title\n\n## 3. What you decide\n\n\
### Q1: Are run panes interactive? Decided: A\n\n\
| Option | Means |\n| --- | --- |\n| **A. Interactive runs (decided)** | In the container |\n| B. Read-only | Follow panes |\n\n\
### Q2: May the board chat act?\n\n\
| Option | Means |\n| --- | --- |\n\
| A. Explain only | It reads state |\n\
| **B. Act on your yes** | It acts after you say yes |\n\
| C. Act freely | It answers itself |\n\n\
Consequences follow.\n\n\
### Q3: Sidebar\n\nNo table here.\n\n\
### Q5: G2's demo date. Decided: We 30\n\nThe date.\n";

    #[test]
    fn parse_tells_open_from_decided() {
        let qs = parse(DOC);
        let ids: Vec<_> = qs.iter().map(|q| (q.id.as_str(), q.is_open())).collect();
        assert_eq!(
            ids,
            [("Q1", false), ("Q2", true), ("Q3", true), ("Q5", false)]
        );
        assert_eq!(qs[0].text, "Are run panes interactive?");
        assert_eq!(qs[0].decided.as_deref(), Some("A"));
        assert_eq!(qs[1].text, "May the board chat act?");
        assert_eq!(qs[3].decided.as_deref(), Some("We 30"));
        assert_eq!(qs[3].text, "G2's demo date.");
        assert!(qs[2].options.is_empty(), "a question without a table");
    }

    #[test]
    fn the_context_is_the_text_around_the_table() {
        let qs = parse(DOC);
        assert_eq!(qs[1].context, "Consequences follow.");
        assert_eq!(qs[2].context, "No table here.");
        let doc = "### Q1: x\n\nBefore.\n\n\n\nMore.\n\n| Option | Means |\n| --- | --- |\n| A. a | b |\n\nAfter.\n";
        assert_eq!(parse(doc)[0].context, "Before.\n\nMore.\n\nAfter.");
    }

    #[test]
    fn the_bold_row_is_recommended_and_listed_first() {
        let q = &parse(DOC)[1];
        assert_eq!(q.options.len(), 3);
        let order: Vec<_> = q
            .options_recommended_first()
            .iter()
            .map(|o| (o.letter.as_str(), o.recommended))
            .collect();
        assert_eq!(order, [("B", true), ("A", false), ("C", false)]);
        let b = &q.options[1];
        assert_eq!(
            (b.label.as_str(), b.means.as_str()),
            ("Act on your yes", "It acts after you say yes")
        );
    }

    #[test]
    fn a_decided_question_keeps_its_rows() {
        let q = &parse(DOC)[0];
        assert_eq!(q.options[0].label, "Interactive runs (decided)");
        assert!(q.options[0].recommended);
    }

    #[test]
    fn decide_rewrites_heading_row_and_adds_the_note_exactly() {
        let out = decide(DOC, "Q2", "A", Some("  keep it\nread-only  "), "2026-12-24").unwrap();
        let want = DOC
            .replace(
                "### Q2: May the board chat act?",
                "### Q2: May the board chat act? Decided: A",
            )
            .replace(
                "| A. Explain only | It reads state |",
                "| **A. Explain only (decided)** | It reads state |",
            )
            .replace(
                "| C. Act freely | It answers itself |\n\nConsequences",
                "| C. Act freely | It answers itself |\n\nOwner's note (2026-12-24): keep it read-only\n\nConsequences",
            );
        assert_eq!(out, want);
    }

    #[test]
    fn a_bold_row_stays_bold_and_gets_decided_inside() {
        let out = decide(DOC, "Q2", "B", None, "2026-12-24").unwrap();
        assert!(out.contains("| **B. Act on your yes (decided)** | It acts after you say yes |"));
        assert!(out.contains("### Q2: May the board chat act? Decided: B\n"));
        assert!(!out.contains("Owner's note"));
        // Only those two lines changed.
        assert_eq!(
            out.lines().zip(DOC.lines()).filter(|(a, b)| a != b).count(),
            2
        );
    }

    #[test]
    fn a_note_directly_under_the_table_gets_a_blank_line_after() {
        let doc =
            "### Q1: x?\n\n| Option | Means |\n| --- | --- |\n| A. a | m |\n| B. b | n |\nText\n";
        let out = decide(doc, "Q1", "B", Some("n"), "2026-12-24").unwrap();
        assert_eq!(
            out,
            "### Q1: x? Decided: B\n\n| Option | Means |\n| --- | --- |\n| A. a | m |\n| **B. b (decided)** | n |\n\nOwner's note (2026-12-24): n\n\nText\n"
        );
    }

    #[test]
    fn the_rewrite_is_parsed_as_decided_with_its_note_outside_the_table() {
        let out = decide(DOC, "Q2", "C", Some("n"), "2026-12-24").unwrap();
        let q = &parse(&out)[1];
        assert_eq!(q.decided.as_deref(), Some("C"));
        assert_eq!(q.options.len(), 3);
    }

    #[test]
    fn decide_refuses_what_it_cannot_place() {
        assert_eq!(
            decide(DOC, "Q9", "A", None, "d"),
            Err(RewriteError::NoSuchQuestion)
        );
        assert_eq!(
            decide(DOC, "Q1", "B", None, "d"),
            Err(RewriteError::AlreadyDecided("A".into()))
        );
        assert_eq!(
            decide(DOC, "Q2", "Z", None, "d"),
            Err(RewriteError::NoSuchOption)
        );
        assert_eq!(
            decide(DOC, "Q3", "A", None, "d"),
            Err(RewriteError::NoSuchOption)
        );
    }
}
