//! The reference column of the panes (SYS-60, ADR-0020): `demo#16` for a bug, `demo F54` for a
//! feature, `demo F54.2` for a story. The SQL counterpart of `b42_feature::names`, as columns to
//! put into a query.

/// The reference of the row of `step_runs` called `s`; `auto mode` for a deciding run, which
/// has no bug and no feature; null for any other that belongs to nothing.
pub fn of_run(s: &str) -> String {
    format!(
        "(select coalesce(rb.name || '#' || b.issue_number, \
                          rf.name || ' F' || f.issue_number \
                              || coalesce('.' || coalesce(t.n, t.position + 1), ''), \
                          case when {s}.step = 'decide' then 'auto mode' end) \
          from (select) one \
          left join bugs b on b.id = {s}.bug_id \
          left join repos rb on rb.id = b.repo_id \
          left join features f on f.id = {s}.feature_id \
          left join repos rf on rf.id = f.repo_id \
          left join stories t on t.feature_id = f.id and t.story_id = {s}.story_id)"
    )
}

/// The reference of the row of `queue_entries` called `q`: of the bug, feature, story or
/// acceptance whose pull request it is, else the repository and the pull request (`demo PR 77`).
pub fn of_queue_entry(q: &str) -> String {
    format!(
        "coalesce( \
             (select r.name || '#' || b.issue_number from bugs b \
              join repos r on r.id = b.repo_id \
              where b.repo_id = {q}.repo_id and b.pr_number = {q}.pr_number limit 1), \
             (select r.name || ' F' || f.issue_number from features f \
              join repos r on r.id = f.repo_id \
              where f.repo_id = {q}.repo_id and f.pr_number = {q}.pr_number limit 1), \
             (select r.name || ' F' || f.issue_number || '.' || coalesce(t.n, t.position + 1) \
              from stories t join features f on f.id = t.feature_id \
              join repos r on r.id = f.repo_id \
              where f.repo_id = {q}.repo_id and t.pr_number = {q}.pr_number limit 1), \
             (select r.name || ' F' || f.issue_number from accepts a \
              join features f on f.id = a.feature_id \
              join repos r on r.id = f.repo_id \
              where f.repo_id = {q}.repo_id and a.pr_number = {q}.pr_number limit 1), \
             (select r.name || ' PR ' || {q}.pr_number from repos r where r.id = {q}.repo_id))"
    )
}

/// The reference of the row of `inbox_items` called `i`: of the bug, feature, story or acceptance
/// that holds the item, else the item's own subject.
pub fn of_item(i: &str) -> String {
    // A question item hangs off its row of `questions`, which names the work like a run does.
    let asked = of_run("k");
    format!(
        "coalesce( \
             (select {asked} from questions k where k.inbox_item_id = {i}.id), \
             (select r.name || '#' || b.issue_number from bugs b \
              join repos r on r.id = b.repo_id where b.inbox_item_id = {i}.id limit 1), \
             (select r.name || ' F' || f.issue_number from features f \
              join repos r on r.id = f.repo_id \
              where f.inbox_item_id = {i}.id or f.rows_item_id = {i}.id limit 1), \
             (select r.name || ' F' || f.issue_number || '.' || coalesce(t.n, t.position + 1) \
              from stories t join features f on f.id = t.feature_id \
              join repos r on r.id = f.repo_id where t.inbox_item_id = {i}.id limit 1), \
             (select r.name || ' F' || f.issue_number from accepts a \
              join features f on f.id = a.feature_id \
              join repos r on r.id = f.repo_id where a.inbox_item_id = {i}.id limit 1), \
             {i}.subject)"
    )
}
