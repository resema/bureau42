//! What an Inbox item that offers `drop` for a story says about the stories after it (#155).
//! Here, because both the story lane and the merge queue raise such an item.

use anyhow::Result;
use sqlx::PgPool;

/// The paragraph about dropping `story_id` of feature `feature_id`. It names the unfinished
/// stories that depend on it, directly or through others, in plan order.
pub async fn drop_warning(pool: &PgPool, feature_id: i64, story_id: &str) -> Result<String> {
    let names: Vec<String> = sqlx::query_scalar(
        "with recursive d(story_id) as ( \
           select story_id from stories where feature_id = $1 and $2 = any(after) \
           union \
           select s.story_id from stories s join d on d.story_id = any(s.after) \
           where s.feature_id = $1) \
         select s.story_id from stories s join d on d.story_id = s.story_id \
         where s.feature_id = $1 and s.state not in ('shipped', 'satisfied', 'dropped') \
         order by s.position",
    )
    .bind(feature_id)
    .bind(story_id)
    .fetch_all(pool)
    .await?;
    let waiting = if names.is_empty() {
        "No unfinished story depends on this one.".to_owned()
    } else {
        format!(
            "Unfinished stories that depend on this one: {}. They cannot start if you drop it.",
            names.join(", ")
        )
    };
    Ok(format!(
        "{waiting}\nThe feature cannot be accepted as planned without this story."
    ))
}
