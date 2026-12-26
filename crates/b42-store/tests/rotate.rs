//! SYS-67: rotating the password, on a throwaway superuser of the test database.

use anyhow::{Result, bail};
use b42_store::rotate::{SecretStore, rotate_password};
use b42_testdb::TestSchema;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, Executor, PgConnection};
use std::cell::RefCell;
use std::collections::HashMap;

const ITEM: &str = "item";
const PENDING: &str = "item-pending";

/// A Keychain in memory; `refuse` names an item that cannot be written.
#[derive(Default)]
struct Fake {
    items: RefCell<HashMap<String, String>>,
    refuse: Option<&'static str>,
}

impl SecretStore for Fake {
    fn read(&self, item: &str) -> Result<Option<String>> {
        Ok(self.items.borrow().get(item).cloned())
    }
    fn write(&self, item: &str, value: &str) -> Result<()> {
        if self.refuse == Some(item) {
            bail!("cannot store {item}");
        }
        self.items.borrow_mut().insert(item.into(), value.into());
        Ok(())
    }
    fn delete(&self, item: &str) -> Result<()> {
        self.items.borrow_mut().remove(item);
        Ok(())
    }
}

struct Role {
    schema: TestSchema,
    name: String,
    options: PgConnectOptions,
}

impl Role {
    async fn new(tag: &str) -> Role {
        let schema = TestSchema::create(tag).await;
        let name = format!("r_{}", schema.name);
        let mut admin = PgConnection::connect(&schema.url).await.unwrap();
        admin
            .execute(format!("create role {name} login superuser password 'old'").as_str())
            .await
            .unwrap();
        let options: PgConnectOptions = schema.url.parse().unwrap();
        let options = options.username(&name).password("old");
        Role {
            schema,
            name,
            options,
        }
    }

    async fn logs_in(&self, password: &str) -> bool {
        let o = self.options.clone().password(password);
        match o.connect().await {
            Ok(c) => {
                c.close().await.unwrap();
                true
            }
            Err(_) => false,
        }
    }

    async fn drop_role(self) {
        let mut admin = PgConnection::connect(&self.schema.url).await.unwrap();
        admin
            .execute(format!("drop role {}", self.name).as_str())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn sys67_rotation_replaces_the_password() {
    let role = Role::new("rot").await;
    let store = Fake::default();

    rotate_password(role.options.clone(), &store, ITEM)
        .await
        .unwrap();

    let new = store.read(ITEM).unwrap().unwrap();
    assert_eq!(new.len(), 64);
    assert_eq!(store.read(PENDING).unwrap(), None);
    assert!(role.logs_in(&new).await);
    assert!(!role.logs_in("old").await);
    role.drop_role().await;
}

#[tokio::test]
async fn sys67_a_store_that_fails_first_changes_nothing() {
    let role = Role::new("rot_first").await;
    let store = Fake {
        refuse: Some(PENDING),
        ..Fake::default()
    };

    let e = rotate_password(role.options.clone(), &store, ITEM)
        .await
        .unwrap_err();

    assert!(format!("{e:#}").contains("nothing changed"), "{e:#}");
    assert!(role.logs_in("old").await);
    role.drop_role().await;
}

#[tokio::test]
async fn sys67_a_store_that_fails_last_puts_the_old_password_back() {
    let role = Role::new("rot_last").await;
    let store = Fake {
        refuse: Some(ITEM),
        ..Fake::default()
    };

    let e = rotate_password(role.options.clone(), &store, ITEM)
        .await
        .unwrap_err();

    assert!(
        format!("{e:#}").contains("the old password is back"),
        "{e:#}"
    );
    assert!(role.logs_in("old").await);
    assert_eq!(store.read(PENDING).unwrap(), None);
    role.drop_role().await;
}

#[tokio::test]
async fn sys67_the_next_run_takes_over_an_interrupted_one() {
    let role = Role::new("rot_again").await;
    // The role was changed, then the process died.
    let store = Fake::default();
    store.write(PENDING, "halfway").unwrap();
    let mut admin = PgConnection::connect(&role.schema.url).await.unwrap();
    admin
        .execute(format!("alter role {} password 'halfway'", role.name).as_str())
        .await
        .unwrap();

    rotate_password(role.options.clone(), &store, ITEM)
        .await
        .unwrap();

    let new = store.read(ITEM).unwrap().unwrap();
    assert!(role.logs_in(&new).await);
    assert_eq!(store.read(PENDING).unwrap(), None);
    role.drop_role().await;
}
