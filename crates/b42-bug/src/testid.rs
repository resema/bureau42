//! Which test is which, from a JUnit report alone: no source is read. A test case is
//! `(classname, name)` as the report gives it; an added test is one in the report of a commit
//! and not in the report of its base. The one place that knows how a report's names relate to
//! files, for pytest and for `cargo nextest`.
//!
//! The nextest shape (classname = binary id `<crate>` or `<crate>::<binary>`, name =
//! `module::test`) is that of cargo-nextest 0.9.154 (`nextest-junit-real.xml` is recorded).
//! ASSUMPTION: a crate's folder has the crate's name.

use crate::ports::{TestCase, TestOutcome};

/// JUnit name without the parametrization suffix.
pub fn base_name(name: &str) -> &str {
    name.split('[').next().unwrap_or(name)
}

/// A pytest classname is the dotted module path, maybe followed by a class. A binary id has no
/// dot, and only a nextest report puts `::` into a name.
fn is_python(classname: &str, name: &str) -> bool {
    !classname.contains("::")
        && !classname.contains(['/', '-'])
        && !name.contains("::")
        && (classname.contains('.')
            || classname.starts_with("test_")
            || classname.ends_with("_test"))
}

/// The pytest file of a classname (ASSUMPTION: a component that starts with an upper-case
/// letter is a class).
fn python_file(classname: &str) -> String {
    let parts: Vec<&str> = classname
        .split('.')
        .take_while(|p| !p.starts_with(|c: char| c.is_uppercase()))
        .collect();
    format!("{}.py", parts.join("/"))
}

/// The file a test case is in, where the report says it: pytest only.
pub fn file_of(classname: &str, name: &str) -> Option<String> {
    is_python(classname, name).then(|| python_file(classname))
}

/// The id stored and shown: `tests/test_x.py::test_y` for pytest (the class is left out),
/// `<binary id>::<module>::<test>` for nextest.
pub fn test_id(classname: &str, name: &str) -> String {
    match file_of(classname, name) {
        Some(file) => format!("{file}::{name}"),
        None => format!("{classname}::{name}"),
    }
}

/// The dotted module of a path without `.py`.
fn module_of(path: &str) -> String {
    path.trim_end_matches('/')
        .trim_end_matches(".py")
        .replace('/', ".")
}

fn in_module(classname: &str, module: &str) -> bool {
    classname == module
        || classname
            .strip_prefix(module)
            .is_some_and(|r| r.starts_with('.'))
}

/// The binary id of the tests under `<crate>/tests/…`: the crate (when the path names it) and
/// the binary (`None` for the `tests/` folder itself).
fn rust_binary(path: &str) -> Option<(Option<&str>, Option<&str>)> {
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    let at = parts.iter().rposition(|p| *p == "tests")?;
    let krate = at.checked_sub(1).map(|i| parts[i]);
    let binary = parts.get(at + 1).map(|b| b.trim_end_matches(".rs"));
    Some((krate, binary))
}

/// Whether the test cases of `classname` come from the file `path`, or from below it when it is
/// a folder (trailing `/`).
pub fn holds(path: &str, classname: &str) -> bool {
    if path.ends_with(".rs") {
        return match rust_binary(path) {
            Some((Some(k), Some(b))) => classname == format!("{k}::{b}"),
            Some((None, Some(b))) => classname.ends_with(&format!("::{b}")),
            _ => false,
        };
    }
    if !path.ends_with('/') {
        return path.ends_with(".py") && in_module(classname, &module_of(path));
    }
    if classname.starts_with(&format!("{}.", module_of(path))) {
        return true;
    }
    match rust_binary(path) {
        Some((Some(k), Some(b))) => classname == format!("{k}::{b}"),
        Some((Some(k), None)) => classname.starts_with(&format!("{k}::")),
        _ => false,
    }
}

/// Whether the file is one the test runner collects tests from, by its path: pytest's
/// `test_*.py` and `*_test.py`, and a Rust test binary (`tests/<b>.rs`, `tests/<b>/main.rs`).
pub fn is_test_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.ends_with(".py") {
        return name.starts_with("test_") || name.ends_with("_test.py");
    }
    if !name.ends_with(".rs") {
        return false;
    }
    let parts: Vec<&str> = path.split('/').collect();
    let n = parts.len();
    (n >= 2 && parts[n - 2] == "tests") || (name == "main.rs" && n >= 3 && parts[n - 3] == "tests")
}

/// Whether the file may hold tests: a test file, or any Rust module of a test binary (not a
/// `mod.rs` helper).
pub fn may_hold_tests(path: &str) -> bool {
    is_test_file(path) || (path.ends_with(".rs") && !path.ends_with("/mod.rs"))
}

/// The file and test of a `<path>::…::<test>` id (the form a story plan writes).
fn path_id(id: &str) -> Option<(&str, &str)> {
    let (file, rest) = id.split_once("::")?;
    if !(file.ends_with(".py") || file.ends_with(".rs")) {
        return None;
    }
    Some((file, rest.rsplit("::").next().unwrap_or(rest)))
}

fn last(name: &str) -> &str {
    base_name(name).rsplit("::").next().unwrap_or(name)
}

/// Whether the stored id `id` names the case. An id with a parametrization suffix names that
/// case only; without one it names every case of the test.
pub fn names(id: &str, classname: &str, name: &str) -> bool {
    let exact = id.ends_with(']');
    let name = if exact { name } else { base_name(name) };
    if id == test_id(classname, name) {
        return true;
    }
    path_id(id).is_some_and(|(file, test)| {
        let found = if exact {
            name.rsplit("::").next().unwrap_or(name)
        } else {
            last(name)
        };
        found == test && holds(file, classname)
    })
}

/// Whether the case is not in the report of the base commit. A collection error is no test, and
/// a module the base could not collect may have held the case already.
pub fn is_added(classname: &str, name: &str, base: &[TestCase]) -> bool {
    !classname.is_empty()
        && !base.iter().any(|b| {
            if b.classname.is_empty() {
                b.outcome == TestOutcome::Failed && in_module(classname, &b.name)
            } else {
                b.classname == classname && base_name(&b.name) == base_name(name)
            }
        })
}

/// The ids of the tests of `head` that `base` does not have, one per test function, in the
/// report's order.
pub fn added(head: &[TestCase], base: &[TestCase]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for c in head {
        let id = test_id(&c.classname, base_name(&c.name));
        if is_added(&c.classname, &c.name, base) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Where the acceptance tests of one feature are: the `acceptance` pattern of `bureau42.toml`
/// with `<n>` filled in, a folder (trailing `/`) or one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acceptance {
    pub path: String,
}

impl Acceptance {
    pub fn new(pattern: &str, n: i32) -> Acceptance {
        Acceptance {
            path: pattern.replace("<n>", &n.to_string()),
        }
    }

    pub fn owns_path(&self, file: &str) -> bool {
        if self.path.ends_with('/') {
            file.starts_with(&self.path)
        } else {
            file == self.path
        }
    }

    pub fn owns(&self, classname: &str) -> bool {
        holds(&self.path, classname)
    }

    /// Whether the case is an acceptance test of any feature.
    pub fn any(pattern: &str, classname: &str) -> bool {
        classname
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|d| d.parse().ok())
            .any(|n| Acceptance::new(pattern, n).owns(classname))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junit::parse_junit_cases;

    const PYTEST: &str = include_str!("../tests/fixtures/pytest-junit-red.xml");
    const NEXTEST: &str = include_str!("../tests/fixtures/nextest-junit-red.xml");

    fn case(classname: &str, name: &str, outcome: TestOutcome) -> TestCase {
        TestCase {
            classname: classname.into(),
            name: name.into(),
            outcome,
        }
    }

    #[test]
    fn sys3_a_recorded_nextest_report_is_read() {
        let head = parse_junit_cases(include_str!("../tests/fixtures/nextest-junit-real.xml"))
            .expect("a readable report");
        let red: Vec<String> = head
            .iter()
            .filter(|c| c.outcome == TestOutcome::Failed)
            .map(|c| test_id(&c.classname, &c.name))
            .collect();
        assert_eq!(
            red,
            [
                "b42-acceptance::tests::inline_red",
                "b42-acceptance::f61::stub",
                "b42-acceptance::f61::zero_discount",
            ]
        );
        let base: Vec<TestCase> = head
            .iter()
            .filter(|c| c.name != "zero_discount")
            .cloned()
            .collect();
        assert_eq!(added(&head, &base), ["b42-acceptance::f61::zero_discount"]);
        let of = Acceptance::new("crates/b42-acceptance/tests/f<n>.rs", 61);
        assert_eq!(head.iter().filter(|c| of.owns(&c.classname)).count(), 3);
    }

    #[test]
    fn sys3_added_tests_are_those_the_base_report_lacks() {
        // (report, cases of the report the base lacks, ids of the added tests)
        let table: [(&str, &[&str], &[&str]); 4] = [
            (PYTEST, &[], &[]),
            (
                PYTEST,
                &["test_vat_rate[0.07]", "test_vat_rate[0.19]"],
                &["tests/test_model.py::test_vat_rate"],
            ),
            (
                PYTEST,
                // A new parameter of a test the base has is no new test.
                &[
                    "test_vat_rate[0.19]",
                    "test_discount_equal_to_subtotal_gives_zero",
                ],
                &["tests/test_model.py::test_discount_equal_to_subtotal_gives_zero"],
            ),
            (
                NEXTEST,
                &[
                    "policy::tests::sys3_new_case",
                    "sys9_zero_discount",
                    "export_writes_two_lines",
                ],
                &[
                    "b42-acceptance::f61::export_writes_two_lines",
                    "b42-bug::policy::tests::sys3_new_case",
                    "b42-bug::lane::sys9_zero_discount",
                ],
            ),
        ];
        for (xml, lacks, want) in table {
            let head = parse_junit_cases(xml).unwrap();
            let base: Vec<TestCase> = head
                .iter()
                .filter(|c| !lacks.contains(&c.name.as_str()))
                .cloned()
                .collect();
            assert_eq!(added(&head, &base), want, "{lacks:?}");
        }
    }

    #[test]
    fn sys3_a_collection_error_is_no_test_and_hides_no_new_one() {
        use TestOutcome::Failed;
        let broken = [case("", "tests.test_new", Failed)];
        assert!(added(&broken, &[]).is_empty());
        // The base could not collect the module: nothing in it is known to be new.
        assert!(!is_added("tests.test_new", "test_a", &broken));
        assert!(!is_added("tests.test_new.TestX", "test_a", &broken));
        assert!(is_added("tests.test_newer", "test_a", &broken));
    }

    #[test]
    fn sys54_stored_ids_name_their_case() {
        // (id, classname, name, names it)
        let table = [
            ("tests/test_m.py::test_a", "tests.test_m", "test_a[1]", true),
            (
                "tests/test_m.py::test_a",
                "tests.test_m.TestX",
                "test_a",
                true,
            ),
            (
                "tests/test_m.py::TestX::test_a",
                "tests.test_m.TestX",
                "test_a",
                true,
            ),
            (
                "tests/test_m.py::test_a[1]",
                "tests.test_m",
                "test_a[1]",
                true,
            ),
            (
                "tests/test_m.py::test_a[1]",
                "tests.test_m",
                "test_a[2]",
                false,
            ),
            ("tests/test_m.py::test_a", "tests.test_n", "test_a", false),
            (
                "tests/acceptance/61/test_accept_61.py::test_x",
                "tests.acceptance.61.test_accept_61",
                "test_x",
                true,
            ),
            ("b42-bug::lane::sys1", "b42-bug::lane", "sys1", true),
            (
                "b42-bug::policy::tests::a",
                "b42-bug",
                "policy::tests::a",
                true,
            ),
            (
                "crates/b42-bug/tests/lane.rs::sys1",
                "b42-bug::lane",
                "sys1",
                true,
            ),
            (
                "crates/b42-bug/tests/lane.rs::m::sys1",
                "b42-bug::lane",
                "m::sys1",
                true,
            ),
            (
                "crates/b42-bug/tests/lane.rs::sys1",
                "b42-feature::lane",
                "sys1",
                false,
            ),
        ];
        for (id, classname, name, want) in table {
            assert_eq!(names(id, classname, name), want, "{id} {classname} {name}");
        }
        assert_eq!(
            test_id("tests.test_m.TestX", "test_a[1]"),
            "tests/test_m.py::test_a[1]"
        );
    }

    #[test]
    fn sys47_the_acceptance_pattern_finds_the_tests_of_a_feature() {
        // (pattern, classname, is feature 6's)
        let table = [
            ("tests/acceptance/<n>/", "tests.acceptance.6.test_a", true),
            (
                "tests/acceptance/<n>/",
                "tests.acceptance.6.test_a.TestX",
                true,
            ),
            ("tests/acceptance/<n>/", "tests.acceptance.61.test_a", false),
            ("tests/acceptance/<n>/", "tests.test_a", false),
            ("tests/acceptance/<n>/", "", false),
            (
                "crates/b42-acceptance/tests/f<n>.rs",
                "b42-acceptance::f6",
                true,
            ),
            (
                "crates/b42-acceptance/tests/f<n>.rs",
                "b42-acceptance::f61",
                false,
            ),
            ("crates/b42-acceptance/tests/f<n>.rs", "b42-bug::f6", false),
            (
                "crates/b42-acceptance/tests/f<n>/",
                "b42-acceptance::f6",
                true,
            ),
        ];
        for (pattern, classname, want) in table {
            let a = Acceptance::new(pattern, 6);
            assert_eq!(a.owns(classname), want, "{pattern} {classname}");
        }
        assert!(Acceptance::any(
            "tests/acceptance/<n>/",
            "tests.acceptance.61.test_a"
        ));
        assert!(!Acceptance::any("tests/acceptance/<n>/", "tests.test_2"));
        for (path, test_file, may) in [
            ("tests/test_a.py", true, true),
            ("tests/a_test.py", true, true),
            ("tests/conftest.py", false, false),
            ("crates/c/tests/f6.rs", true, true),
            ("crates/c/tests/it/main.rs", true, true),
            ("crates/c/tests/it/part.rs", false, true),
            ("crates/c/tests/common/mod.rs", false, false),
        ] {
            assert_eq!((is_test_file(path), may_hold_tests(path)), (test_file, may));
        }
    }
}
