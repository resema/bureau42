//! Parse the JUnit XML pytest writes (`--junitxml`) into test cases and failing tests.

use crate::ports::{FailedTest, TestCase, TestOutcome};
use anyhow::{Context, Result};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

fn attr(e: &BytesStart, key: &str) -> Result<String> {
    for a in e.attributes() {
        let a = a?;
        if a.key.as_ref() == key.as_bytes() {
            return Ok(a.unescape_value()?.into_owned());
        }
    }
    Ok(String::new())
}

/// Every `testcase` with a `failure` or `error` child, in file order.
pub fn parse_junit(xml: &str) -> Result<Vec<FailedTest>> {
    Ok(read(xml)?.0)
}

/// Every `testcase` with its outcome, in file order. A document that ends inside an element is
/// an error, so a cut-off report does not count.
pub fn parse_junit_cases(xml: &str) -> Result<Vec<TestCase>> {
    let (_, cases, open) = read(xml)?;
    anyhow::ensure!(open == 0, "invalid JUnit XML: it ends inside an element");
    Ok(cases)
}

/// Record the outcome a child element gives the last case; `failure` and `error` win.
fn mark(cases: &mut [TestCase], tag: &[u8]) {
    let Some(c) = cases.last_mut() else { return };
    match tag {
        b"failure" | b"error" => c.outcome = TestOutcome::Failed,
        b"skipped" if c.outcome == TestOutcome::Passed => c.outcome = TestOutcome::Skipped,
        _ => {}
    }
}

fn new_case(classname: String, name: String) -> TestCase {
    TestCase {
        classname,
        name,
        outcome: TestOutcome::Passed,
    }
}

/// The failures, all cases, and how many elements are still open at the end.
fn read(xml: &str) -> Result<(Vec<FailedTest>, Vec<TestCase>, usize)> {
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    let mut cases = Vec::new();
    let mut depth = 0usize;
    // The open testcase (classname, name) and the open failure, if any.
    let mut case: Option<(String, String)> = None;
    let mut open: Option<FailedTest> = None;
    loop {
        match reader.read_event().context("invalid JUnit XML")? {
            Event::Start(e) => {
                depth += 1;
                match e.name().as_ref() {
                    b"testcase" => {
                        let (c, n) = (attr(&e, "classname")?, attr(&e, "name")?);
                        cases.push(new_case(c.clone(), n.clone()));
                        case = Some((c, n));
                    }
                    tag @ b"skipped" if case.is_some() => mark(&mut cases, tag),
                    tag @ (b"failure" | b"error") => {
                        if let Some((c, n)) = &case {
                            mark(&mut cases, tag);
                            open = Some(FailedTest {
                                classname: c.clone(),
                                name: n.clone(),
                                message: attr(&e, "message")?,
                                details: String::new(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => {
                if e.name().as_ref() == b"testcase" {
                    cases.push(new_case(attr(&e, "classname")?, attr(&e, "name")?));
                } else if case.is_some() {
                    mark(&mut cases, e.name().as_ref());
                }
                if matches!(e.name().as_ref(), b"failure" | b"error")
                    && let Some((c, n)) = &case
                {
                    out.push(FailedTest {
                        classname: c.clone(),
                        name: n.clone(),
                        message: attr(&e, "message")?,
                        details: String::new(),
                    });
                }
            }
            Event::Text(t) => {
                if let Some(f) = &mut open {
                    f.details.push_str(&t.unescape()?);
                }
            }
            Event::CData(t) => {
                if let Some(f) = &mut open {
                    f.details.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Event::End(e) => {
                depth = depth.saturating_sub(1);
                match e.name().as_ref() {
                    b"failure" | b"error" => out.extend(open.take()),
                    b"testcase" => case = None,
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok((out, cases, depth))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: &str = include_str!("../tests/fixtures/pytest-junit-red.xml");

    #[test]
    fn sys3_junit_lists_failures_and_errors_but_not_passes_or_skips() {
        let f = parse_junit(RED).unwrap();
        let names: Vec<_> = f.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "test_discount_equal_to_subtotal_gives_zero",
                "test_vat_rate[0.07]",
                "test_vat_rate[0.19]",
                "test_import_error",
            ]
        );
        assert_eq!(f[0].classname, "tests.test_model");
    }

    #[test]
    fn sys3_junit_keeps_message_and_unescaped_details() {
        let f = parse_junit(RED).unwrap();
        assert_eq!(f[0].message, "assert Decimal('-0.00') == Decimal('0.00')");
        assert!(f[0].details.contains("> "));
        assert!(f[0].details.contains("tests/test_model.py:88"));
    }

    #[test]
    fn sys3_junit_of_a_green_run_is_empty() {
        let green = r#"<testsuites><testsuite><testcase classname="tests.t" name="test_a" /></testsuite></testsuites>"#;
        assert!(parse_junit(green).unwrap().is_empty());
    }

    #[test]
    fn sys47_junit_cases_carry_their_outcome() {
        let cases = parse_junit_cases(RED).unwrap();
        let outcomes: Vec<TestOutcome> = cases.iter().map(|c| c.outcome).collect();
        use TestOutcome::{Failed, Passed, Skipped};
        assert_eq!(outcomes, [Passed, Failed, Failed, Failed, Skipped, Failed]);
        assert!(parse_junit_cases("<testsuites><testsuite>").is_err());
        assert!(parse_junit_cases("<testsuites></testsuite>").is_err());
        assert!(parse_junit_cases("no xml").unwrap().is_empty());
    }

    #[test]
    fn sys3_junit_rejects_broken_xml() {
        assert!(
            parse_junit("<testsuites><testcase classname=\"a\" name=\"b\"></testsuites>").is_err()
        );
    }
}
