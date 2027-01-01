#!/bin/zsh
# mergechain.sh: merge approved PRs one after the other, safely.
# For each PR: rebase its branch onto main if it is behind, wait for green CI on
# that exact head (no run on it failed: markdown always, ci unless the PR is
# doc-only), refuse if main moved since, then merge only that head
# (--match-head-commit). Stops at the first conflict, red or timed-out CI, or
# moved main. After a merge it removes the PR's worktree, local and remote
# branch and its build dir target-<worktree name>.
# Merging still needs the owner's word: run this only for PRs the owner said to merge.
# It refuses, before touching the branch, a PR that bureau42's own merge queue holds
# (it would race the queue: a rebase here cancels the queue's CI run) and a PR that
# adds a migration whose number main already has (only the queue renumbers).
# Usage: scripts/mergechain.sh <pr-number>...   (run inside the repo; needs gh and zsh)
# B42 names the b42 binary (default: the live build); B42_REPO its name of this repository.
root=$(git rev-parse --show-toplevel) || exit 1
cd $root
tmp=$(mktemp -d "${TMPDIR:-/tmp}/mergechain.XXXXXX") || exit 1
b42=${B42:-$HOME/.local/share/bureau42/current/b42}
b42repo=${B42_REPO:-$(gh repo view --json name -q .name 2>/dev/null)}
for n in "$@"; do
  # An entry that is not merged, failed or cancelled is the queue's to merge.
  if [ -x "$b42" ] && [ -n "$b42repo" ]; then
    held=$("$b42" queue status "$b42repo" 2>/dev/null | grep -E "^#[0-9]+ pr $n " | grep -vE "^#[0-9]+ pr $n (merged|failed|cancelled)")
    if [ -n "$held" ]; then echo "#$n IN BUREAU42'S QUEUE (${held%%$'\n'*}): let the queue merge it, or cancel that entry first"; exit 1; fi
  fi
  # Migrations are crates/<crate>/migrations/NNNN_<name>.sql; two with one number break sqlx.
  git fetch -q origin
  for m in $(gh pr view $n --json files -q '.files[].path' 2>/dev/null | grep -E '^crates/[^/]+/migrations/[0-9]+_[^/]+\.sql$'); do
    dir=${m:h}; num=${${m:t}%%_*}
    clash=$(git ls-tree --name-only origin/main "$dir/" 2>/dev/null | grep -E "/${num}_" | grep -vxF "$m")
    if [ -n "$clash" ]; then echo "#$n MIGRATION NUMBER TAKEN: $m, main has ${clash//$'\n'/ }: let bureau42's queue renumber and merge it"; exit 1; fi
  done
  br=$(gh pr view $n --json headRefName -q .headRefName 2>/dev/null)
  wt=$(git worktree list | awk -v b="[$br]" '$3==b{print $1}')
  git fetch -q origin
  if [ -z "$wt" ]; then wt=$tmp/wt-$n; git worktree add -q $wt origin/$br 2>/dev/null; (cd $wt && git checkout -q -B $br origin/$br); fi
  cd $wt
  git checkout -q $br; git reset -q --hard origin/$br
  if ! git merge-base --is-ancestor origin/main HEAD; then
    if ! git rebase -q origin/main; then echo "#$n CONFLICT: $(git diff --name-only --diff-filter=U | tr '\n' ' ')"; git rebase --abort; exit 1; fi
    git push -q --force-with-lease origin $br 2>&1 | grep -v '^remote:'
    sleep 15
  fi
  head=$(git rev-parse HEAD); cd $root
  # The workflows that must show up on the head. ci skips a doc-only PR (the `paths` rule in
  # ci.yml); an unreadable or truncated file list counts as code.
  need=(markdown)
  files=$(gh pr view $n --json files,changedFiles -q 'if .changedFiles > (.files|length) then "truncated" else .files[].path end' 2>/dev/null)
  if [ -z "$files" ] || echo "$files" | grep -qE '^(playbooks|demo)/' || echo "$files" | grep -qvE '(\.md$|^docs/)'; then need+=(ci); fi
  # A `skipped` run is the pull request side of a lane branch (ci.yml): not red, but not the
  # success that `need` asks for either.
  for i in {1..90}; do
    runs=$(gh run list --commit $head --json databaseId,workflowName,status,conclusion -q '.[]|"\(.workflowName) \(.databaseId) \(.status) \(.conclusion)"' 2>/dev/null)
    red=$(echo "$runs" | grep ' completed ' | grep -vE ' completed (success|skipped)$')
    [ -n "$red" ] && { echo "#$n CI RED ${red//$'\n'/, } head $head"; exit 1; }
    # Green: every run is over and each needed workflow has a success.
    ok=1
    echo "$runs" | grep -qvE ' completed (success|skipped)$' && ok=0
    for w in $need; do echo "$runs" | grep -q "^$w .* completed success$" || ok=0; done
    (( ok )) && break
    sleep 20
  done
  (( ok )) || { echo "#$n CI TIMEOUT (need $need) ${runs//$'\n'/, }"; exit 1; }
  # CI must have run on exactly what lands: main may not have moved since, and the head must be the tested one.
  git fetch -q origin
  if ! git merge-base --is-ancestor origin/main $head; then echo "#$n MAIN MOVED since CI on ${head:0:7}: rerun the helper"; exit 1; fi
  gh pr merge $n --merge --match-head-commit $head >/dev/null 2>&1 || { echo "#$n MERGE FAILED (head changed or not mergeable)"; exit 1; }
  echo "#$n merged (head ${head:0:7}, runs $(echo "$runs" | awk '{print $1" "$2}' | paste -sd, -))"
  # Clean up right away: worktree, local + remote branch, and its build dir
  # target-<worktree name> (also tried without dashes).
  [ "$wt" != "$root" ] && git worktree remove --force "$wt" 2>/dev/null && echo "  worktree removed: $wt"
  git branch -D "$br" >/dev/null 2>&1 && echo "  local branch deleted: $br"
  git push -q origin --delete "$br" 2>/dev/null && echo "  remote branch deleted: $br"
  name=${wt:t}
  for td in $root/target-$name $root/target-${name//-/}; do
    if [ -d "$td" ]; then
      rm -rf "$td" 2>/dev/null && echo "  build dir deleted: $td" || echo "  could not delete, run: rm -rf $td"
    fi
  done
  sleep 5
done
rmdir $tmp 2>/dev/null
echo ALL DONE
