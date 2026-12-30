//! `allowed_hosts` of the settings file (F184, SYS-101). In a test program of its own: the file is
//! set once per process, so the tests share one path and take turns.

use b42_store::settings;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The settings file of this test program, absent at the start of each test.
struct Config {
    file: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl Config {
    fn absent() -> Config {
        static TURN: Mutex<()> = Mutex::new(());
        static FILE: OnceLock<PathBuf> = OnceLock::new();
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let file = FILE.get_or_init(|| {
            let dir = std::env::temp_dir().join(format!("b42-allowed-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("config.toml");
            settings::enable_file(file.clone());
            file
        });
        if file.is_dir() {
            std::fs::remove_dir(file).unwrap();
        } else if file.exists() {
            std::fs::remove_file(file).unwrap();
        }
        Config {
            file: file.clone(),
            _turn: turn,
        }
    }

    fn write(&self, text: &str) {
        std::fs::write(&self.file, text).unwrap();
    }
}

/// The hosts read now, sorted: the order is not part of the contract.
fn hosts() -> Vec<String> {
    let mut hosts = settings::allowed_hosts().unwrap();
    hosts.sort();
    hosts
}

/// Each entry, beside a valid one, makes the read an error that names the file.
fn assert_refused(entries: &[&str]) {
    let config = Config::absent();
    for entry in entries {
        config.write(&format!("allowed_hosts = [\"example.org\", {entry:?}]\n"));
        match settings::allowed_hosts() {
            Ok(got) => panic!("{entry:?} was accepted: {got:?}"),
            Err(e) => {
                let e = format!("{e:#}");
                assert!(e.contains("config.toml"), "{entry:?}: {e}");
            }
        }
    }
}

#[test]
fn f184_allowed_hosts_is_empty_without_a_file() {
    let _config = Config::absent();
    assert_eq!(hosts(), Vec::<String>::new());
}

#[test]
fn f184_allowed_hosts_is_empty_without_an_entry() {
    let config = Config::absent();
    for text in [
        "",
        "# only a comment\n",
        "usage_limit_percent = 95\n",
        "allowed_hosts = []\n",
        "[agent]\ndefault = \"codex\"\n",
    ] {
        config.write(text);
        assert_eq!(hosts(), Vec::<String>::new(), "{text:?}");
    }
}

#[test]
fn f184_allowed_hosts_reads_the_owners_exact_host_names() {
    let config = Config::absent();
    let longest_label = format!("{}.example", "a".repeat(63));
    let mut want = vec![
        "example.com".to_string(),
        "api.example.com".to_string(),
        "release-assets.githubusercontent.com".to_string(),
        "a1.b-2.example".to_string(),
        "xn--bcher-kva.example".to_string(),
        longest_label,
    ];
    config.write(&format!("allowed_hosts = {want:?}\n"));
    want.sort();
    assert_eq!(hosts(), want);
}

#[test]
fn f184_allowed_hosts_counts_a_changed_file_at_the_next_read() {
    let config = Config::absent();
    assert_eq!(hosts(), Vec::<String>::new());
    config.write("allowed_hosts = [\"example.com\"]\n");
    assert_eq!(hosts(), ["example.com"]);
    config.write("allowed_hosts = [\"example.com\", \"example.org\"]\n");
    assert_eq!(hosts(), ["example.com", "example.org"]);
    config.write("allowed_hosts = [\"example.org\"]\n");
    assert_eq!(hosts(), ["example.org"]);
    config.write("allowed_hosts = [\"*.example.org\"]\n");
    assert!(settings::allowed_hosts().is_err());
    std::fs::remove_file(&config.file).unwrap();
    assert_eq!(hosts(), Vec::<String>::new());
}

#[test]
fn f184_allowed_hosts_refuses_a_wildcard() {
    assert_refused(&[
        "*",
        "*.example.com",
        "api.*.com",
        "example.*",
        ".example.com",
    ]);
}

#[test]
fn f184_allowed_hosts_refuses_a_scheme() {
    assert_refused(&["https://example.com", "http://example.com", "//example.com"]);
}

#[test]
fn f184_allowed_hosts_refuses_a_port() {
    assert_refused(&["example.com:443", "example.com:8080", "example.com:"]);
}

#[test]
fn f184_allowed_hosts_refuses_a_path() {
    assert_refused(&["example.com/", "example.com/index", "example.com/a/b"]);
}

#[test]
fn f184_allowed_hosts_refuses_an_ip_address() {
    assert_refused(&[
        "127.0.0.1",
        "10.0.0.5",
        "93.184.216.34",
        "::1",
        "2001:db8::1",
        "[2001:db8::1]",
    ]);
}

#[test]
fn f184_allowed_hosts_refuses_what_is_no_valid_host_name() {
    let long_label = format!("{}.example", "a".repeat(64));
    let long_name = vec!["a".repeat(63); 4].join(".");
    assert_refused(&[
        "",
        " ",
        "exa mple.com",
        "example..com",
        "-example.com",
        "example-.com",
        "exa_mple.com",
        "user@example.com",
        "example.com?q=1",
        "example.com#a",
        &long_label,
        &long_name,
    ]);
}

#[test]
fn f184_allowed_hosts_of_an_invalid_file_is_an_error() {
    let config = Config::absent();
    for text in [
        "nonsense",
        "allowed_hosts = [\"example.com\"\n",
        "allowed_hosts = \"example.com\"\n",
        "allowed_hosts = [1]\n",
        "allowed_host = [\"example.com\"]\n",
    ] {
        config.write(text);
        match settings::allowed_hosts() {
            Ok(got) => panic!("{text:?} was accepted: {got:?}"),
            Err(e) => {
                let e = format!("{e:#}");
                assert!(e.contains("config.toml"), "{text:?}: {e}");
            }
        }
    }
    // A file that cannot be read is not the same as no file.
    std::fs::remove_file(&config.file).unwrap();
    std::fs::create_dir(&config.file).unwrap();
    assert!(settings::allowed_hosts().is_err());
}

#[test]
fn f184_one_file_holds_agent_allowed_hosts_and_usage_limit_percent() {
    let config = Config::absent();
    config.write(
        "allowed_hosts = [\"example.com\"]\n\
         usage_limit_percent = 95\n\
         \n\
         [agent]\n\
         default = \"claude\"\n\
         \n\
         [agent.steps.test]\n\
         agent = \"codex\"\n\
         model = \"gpt-x\"\n\
         effort = \"medium\"\n",
    );
    assert_eq!(hosts(), ["example.com"]);
    assert_eq!(settings::usage_limit().unwrap(), Some(0.95));
}
