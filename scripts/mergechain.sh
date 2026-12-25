#!/bin/zsh
# mergechain.sh: merge approved PRs one after the other, safely.
# For each PR: rebase its branch onto main if it is behind, wait for green CI on
# that exact head, refuse if main moved since, then merge only that head
# (--match-head-commit). Stops at the first conflict, red or timed-out CI, or
# moved main. After a merge it removes the PR's worktree, local and remote
# branch and its build dir target-<worktree name>.
# Merging still needs the owner's word: run this only for PRs the owner said to merge.
# Usage: scripts/mergechain.sh <pr-number>...   (run inside the repo; needs gh and zsh)
root=$(git rev-parse --show-toplevel) || exit 1
cd $root
tmp=$(mktemp -d "${TMPDIR:-/tmp}/mergechain.XXXXXX") || exit 1
for n in "$@"; do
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
  for i in {1..90}; do
    r=$(gh run list --commit $head --json databaseId,status,conclusion -q '.[0]|"\(.databaseId) \(.status) \(.conclusion)"' 2>/dev/null)
    case "$r" in *" completed success") break;; *" completed "*) echo "#$n CI RED $r head $head"; exit 1;; esac
    sleep 20
  done
  case "$r" in *" completed success") ;; *) echo "#$n CI TIMEOUT $r"; exit 1;; esac
  # CI must have run on exactly what lands: main may not have moved since, and the head must be the tested one.
  git fetch -q origin
  if ! git merge-base --is-ancestor origin/main $head; then echo "#$n MAIN MOVED since CI on ${head:0:7}: rerun the helper"; exit 1; fi
  gh pr merge $n --merge --match-head-commit $head >/dev/null 2>&1 || { echo "#$n MERGE FAILED (head changed or not mergeable)"; exit 1; }
  echo "#$n merged (head ${head:0:7}, run ${r%% *})"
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
