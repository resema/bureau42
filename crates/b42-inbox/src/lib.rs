//! The Inbox: items the owner must decide, in Postgres, answered once.

pub mod author;
pub mod cli;
pub mod decision;
pub mod notify;
pub mod render;
pub mod selfcontained;
pub mod store;
pub mod tui;

pub use author::{Answered, Author, answered, author_words, diff_fingerprint};
pub use notify::{HerdrNotifier, Notifier};
pub use selfcontained::assert_self_contained;
pub use store::{AnswerError, Item, NewItem};
