//! SYS-67, seen from a container. Needs Docker and the Keychain, so it runs only on
//! request: `cargo test -p b42-store --test probe -- --ignored`. It starts its own
//! Postgres, set up like the live one was, and uses a Keychain item of its own.

use b42_store::keychain;
use b42_store::rotate::{Keychain, rotate_password};
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection};
use std::process::Command;
use std::time::Duration;

const OLD: &str = "b42dev";

struct Throwaway {
    container: String,
    item: String,
}

impl Drop for Throwaway {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "-fv", &self.container])
            .output();
        let _ = keychain::delete(&self.item);
        let _ = keychain::delete(&format!("{}-pending", self.item));
    }
}

fn docker(args: &[&str]) -> String {
    let out = Command::new("docker").args(args).output().unwrap();
    assert!(out.status.success(), "docker {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// `select 1` from another container; the password is not on the command line.
fn login(port: &str, password: &str) -> std::process::Output {
    Command::new("docker")
        .args(["run", "--rm", "-e", "PGPASSWORD"])
        .args(["--add-host", "host.docker.internal:host-gateway"])
        .args(["postgres:17", "psql", "-h", "host.docker.internal"])
        .args(["-p", port, "-U", "postgres", "-c", "select 1"])
        .env("PGPASSWORD", password)
        .output()
        .unwrap()
}

#[tokio::test]
#[ignore = "needs Docker and the Keychain"]
async fn sys67_a_container_cannot_log_in_with_the_old_password() {
    let t = Throwaway {
        container: format!("bureau42-test-{}", std::process::id()),
        item: format!("bureau42-test-{}", std::process::id()),
    };
    docker(&[
        "run",
        "-d",
        "--name",
        &t.container,
        "-e",
        &format!("POSTGRES_PASSWORD={OLD}"),
        "-p",
        "127.0.0.1::5432",
        "postgres:17",
    ]);
    let published = docker(&["port", &t.container, "5432/tcp"]);
    let port = published.rsplit(':').next().unwrap();
    let options = PgConnectOptions::new_without_pgpass()
        .host("127.0.0.1")
        .port(port.parse().unwrap())
        .username("postgres")
        .password(OLD);
    let mut tries = 0;
    loop {
        match options.connect().await {
            Ok(c) => break c.close().await.unwrap(),
            Err(e) if tries > 60 => panic!("Postgres did not start: {e}"),
            Err(_) => tries += 1,
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // The probe reaches the server: with the old password it gets in before the change.
    // (Docker Desktop reaches a port on 127.0.0.1; plain Linux does not.)
    let before = login(port, OLD);
    assert!(before.status.success(), "{before:?}");

    rotate_password(options, &Keychain, &t.item).await.unwrap();

    let after = login(port, OLD);
    assert!(!after.status.success(), "{after:?}");
    let why = String::from_utf8_lossy(&after.stderr);
    assert!(why.contains("password authentication failed"), "{why}");
    let new = keychain::read(&t.item).unwrap().unwrap();
    assert!(login(port, &new).status.success());
}
