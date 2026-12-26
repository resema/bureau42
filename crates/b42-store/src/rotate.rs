//! A new random password for the role bureau42 logs in with (SYS-67).
//!
//! Order: (1) the new password goes to a second Keychain item, `<item>-pending`; (2) the
//! role gets it, as a SCRAM verifier, so the clear text reaches no server log; (3) a new
//! connection logs in with it; (4) it replaces `<item>` and the pending one goes. A failure
//! in 2 to 4 puts the old verifier back over the first connection. If even that fails, or
//! the process dies, the password is in the pending item, and the next run takes it over.

use crate::{database, keychain};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, Executor, PgConnection};
use std::io::Read;

/// Where the passwords are kept: the Keychain, or a fake in a test.
pub trait SecretStore {
    fn read(&self, item: &str) -> Result<Option<String>>;
    fn write(&self, item: &str, value: &str) -> Result<()>;
    fn delete(&self, item: &str) -> Result<()>;
}

/// The macOS Keychain.
pub struct Keychain;

impl SecretStore for Keychain {
    fn read(&self, item: &str) -> Result<Option<String>> {
        keychain::read(item)
    }
    fn write(&self, item: &str, value: &str) -> Result<()> {
        keychain::write(item, value)
    }
    fn delete(&self, item: &str) -> Result<()> {
        keychain::delete(item)
    }
}

fn pending(item: &str) -> String {
    format!("{item}-pending")
}

/// The options `rotate_password` starts from: as for every command, or the pending
/// password when an interrupted first rotation left nothing else.
pub fn rotation_options(store: &dyn SecretStore) -> Result<PgConnectOptions> {
    database::database_options().or_else(|e| {
        match store.read(&pending(&database::keychain_item()))? {
            Some(p) => database::local_options(&p),
            None => Err(e),
        }
    })
}

/// Give the role of `options` a new random password and keep it in `item`.
pub async fn rotate_password(
    options: PgConnectOptions,
    store: &dyn SecretStore,
    item: &str,
) -> Result<()> {
    let pending = pending(item);
    let mut conn = match options.connect().await {
        Ok(c) => c,
        // An earlier run changed the role and stopped before it could say so.
        Err(e) => {
            let unreachable = || anyhow!(e).context("cannot reach the database; nothing changed");
            let Some(p) = store.read(&pending)? else {
                return Err(unreachable());
            };
            let Ok(c) = options.clone().password(&p).connect().await else {
                return Err(unreachable());
            };
            store.write(item, &p)?;
            c
        }
    };
    let (role, user): (String, String) =
        sqlx::query_as("select quote_ident(current_user), current_user::text")
            .fetch_one(&mut conn)
            .await
            .context("nothing changed")?;
    // Kept as it is, to put back: no need to know the old password.
    let old: Option<String> =
        sqlx::query_scalar("select rolpassword from pg_authid where rolname = $1")
            .bind(&user)
            .fetch_one(&mut conn)
            .await
            .context("cannot read the old password verifier; nothing changed")?;

    let new = hex(&random::<32>()?);
    let verifier = scram_verifier(&new, &random::<16>()?)?;
    store
        .write(&pending, &new)
        .context("nothing changed: the new password cannot be stored")?;

    let changed = apply(&mut conn, &options, &role, &verifier, &new).await;
    let kept = changed.and_then(|()| store.write(item, &new));
    if let Err(e) = kept {
        return match set_password(&mut conn, &role, old.as_deref()).await {
            Ok(()) => {
                let _ = store.delete(&pending);
                Err(e.context("the old password is back"))
            }
            Err(_) => Err(e.context(format!(
                "the role may have the new password, kept in Keychain item {pending}: run \
                 `b42 db rotate-password` again"
            ))),
        };
    }
    // Harmless when it stays: it is the same password as `item`.
    let _ = store.delete(&pending);
    let _ = conn.close().await;
    Ok(())
}

/// Change the role and prove the change with a new login.
async fn apply(
    conn: &mut PgConnection,
    options: &PgConnectOptions,
    role: &str,
    verifier: &str,
    new: &str,
) -> Result<()> {
    set_password(conn, role, Some(verifier)).await?;
    let check = options
        .clone()
        .password(new)
        .connect()
        .await
        .context("cannot log in with the new password")?;
    let _ = check.close().await;
    Ok(())
}

/// `verifier` is base64 and punctuation from the server or from us: no quote in it.
async fn set_password(conn: &mut PgConnection, role: &str, verifier: Option<&str>) -> Result<()> {
    let value = match verifier {
        Some(v) if v.contains('\'') => bail!("unexpected password verifier"),
        Some(v) => format!("'{v}'"),
        None => "null".to_owned(),
    };
    conn.execute(format!("alter role {role} password {value}").as_str())
        .await
        .context("cannot change the password")?;
    Ok(())
}

/// The form Postgres stores for `scram-sha-256` (RFC 5802), with 4096 rounds.
fn scram_verifier(password: &str, salt: &[u8]) -> Result<String> {
    const ROUNDS: u32 = 4096;
    let hmac = |key: &[u8], data: &[u8]| -> Result<[u8; 32]> {
        let mut m = Hmac::<Sha256>::new_from_slice(key).context("hmac key")?;
        m.update(data);
        Ok(m.finalize().into_bytes().into())
    };
    // PBKDF2 with one block.
    let mut u = hmac(password.as_bytes(), &[salt, &1u32.to_be_bytes()].concat())?;
    let mut salted = u;
    for _ in 1..ROUNDS {
        u = hmac(password.as_bytes(), &u)?;
        for (s, x) in salted.iter_mut().zip(u) {
            *s ^= x;
        }
    }
    let stored = Sha256::digest(hmac(&salted, b"Client Key")?);
    let server = hmac(&salted, b"Server Key")?;
    Ok(format!(
        "SCRAM-SHA-256${ROUNDS}:{}${}:{}",
        STANDARD.encode(salt),
        STANDARD.encode(stored),
        STANDARD.encode(server)
    ))
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .context("cannot read random bytes")?;
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
