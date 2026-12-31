//! `Inbox` over `inbox_items`, with the toast of a new item.

use anyhow::{Context, Result};
use async_trait::async_trait;
use b42_bug::ports::{Answer, Inbox};
use b42_inbox::Notifier;
use b42_inbox::store::{self, NewItem};
use sqlx::PgPool;
use std::sync::Arc;

pub struct DbInbox {
    pool: PgPool,
    notifier: Arc<dyn Notifier>,
}

impl DbInbox {
    pub fn new(pool: PgPool, notifier: Arc<dyn Notifier>) -> DbInbox {
        DbInbox { pool, notifier }
    }

    async fn show(&self, subject: &str, title: &str) {
        let (n, head, t) = (
            self.notifier.clone(),
            format!("{subject} needs you"),
            title.to_owned(),
        );
        // The toast runs a process; keep it off the async threads.
        let _ = tokio::task::spawn_blocking(move || n.notify(&head, &t)).await;
    }

    async fn show_item(&self, item: i64) -> Result<()> {
        let (subject, title): (String, String) =
            sqlx::query_as("select subject, title from inbox_items where id = $1")
                .bind(item)
                .fetch_optional(&self.pool)
                .await?
                .with_context(|| format!("no inbox item {item}"))?;
        self.show(&subject, &title).await;
        Ok(())
    }

    /// The item's answer with its note and who gave it; `None` while it is open.
    async fn read_answer(&self, item: i64) -> Result<Option<Answer>> {
        let row: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("select answer, note from inbox_items where id = $1")
                .bind(item)
                .fetch_optional(&self.pool)
                .await?;
        let (answer, note) = row.with_context(|| format!("no inbox item {item}"))?;
        let Some(option) = answer else {
            return Ok(None);
        };
        let author = store::answered_by(&self.pool, item).await?;
        Ok(Some(Answer {
            option,
            note,
            author,
        }))
    }
}

#[async_trait]
impl Inbox for DbInbox {
    async fn raise_exception(
        &self,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        let item = NewItem {
            kind: "exception".into(),
            subject: subject.into(),
            title: title.into(),
            body: body.into(),
            options: options.iter().map(|o| o.to_string()).collect(),
        };
        item.validate().map_err(anyhow::Error::msg)?;
        let id = store::add(&self.pool, &item).await?;
        self.show(subject, title).await;
        Ok(id)
    }

    async fn toast(&self, item: i64) -> Result<()> {
        self.show_item(item).await
    }

    async fn answer(&self, item: i64) -> Result<Option<String>> {
        let row: Option<Option<String>> =
            sqlx::query_scalar("select answer from inbox_items where id = $1")
                .bind(item)
                .fetch_optional(&self.pool)
                .await?;
        row.with_context(|| format!("no inbox item {item}"))
    }

    async fn answer_with_author(&self, item: i64) -> Result<Option<Answer>> {
        self.read_answer(item).await
    }
}

#[async_trait]
impl b42_feature::FeatureInbox for DbInbox {
    async fn raise(
        &self,
        kind: &str,
        subject: &str,
        title: &str,
        body: &str,
        options: &[&str],
    ) -> Result<i64> {
        let item = NewItem {
            kind: kind.into(),
            subject: subject.into(),
            title: title.into(),
            body: body.into(),
            options: options.iter().map(|o| o.to_string()).collect(),
        };
        item.validate().map_err(anyhow::Error::msg)?;
        let id = store::add(&self.pool, &item).await?;
        self.show(subject, title).await;
        Ok(id)
    }

    async fn toast(&self, item: i64) -> Result<()> {
        self.show_item(item).await
    }

    async fn answer(&self, item: i64) -> Result<Option<b42_feature::Answer>> {
        // This port has no author yet, so bureau42's note names it itself (F179).
        Ok(self.read_answer(item).await?.map(|a| {
            let note = match a.note {
                Some(n) if a.author.unconfirmed && !n.trim().is_empty() => {
                    Some(format!("{}: {n}", a.author.words))
                }
                note => note,
            };
            b42_feature::Answer {
                option: a.option,
                note,
            }
        }))
    }
}
