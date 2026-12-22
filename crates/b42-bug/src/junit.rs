//! Parse the JUnit XML pytest writes (`--junitxml`) into failing tests.

use crate::ports::FailedTest;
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
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    // The open testcase (classname, name) and the open failure, if any.
    let mut case: Option<(String, String)> = None;
    let mut open: Option<FailedTest> = None;
    loop {
        match reader.read_event().context("invalid JUnit XML")? {
            Event::Start(e) => match e.name().as_ref() {
                b"testcase" => case = Some((attr(&e, "classname")?, attr(&e, "name")?)),
                b"failure" | b"error" => {
                    if let Some((c, n)) = &case {
                        open = Some(FailedTest {
                            classname: c.clone(),
                            name: n.clone(),
                            message: attr(&e, "message")?,
                            details: String::new(),
                        });
                    }
                }
                _ => {}
            },
            Event::Empty(e) => {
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
            Event::End(e) => match e.name().as_ref() {
                b"failure" | b"error" => out.extend(open.take()),
                b"testcase" => case = None,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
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
    fn sys3_junit_rejects_broken_xml() {
        assert!(
            parse_junit("<testsuites><testcase classname=\"a\" name=\"b\"></testsuites>").is_err()
        );
    }
}
