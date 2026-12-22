# /// script
# requires-python = ">=3.12"
# dependencies = ["pytest>=8", "psycopg[binary]>=3.2"]
# ///
"""Black-box acceptance tests for the merge-queue round (round2/task/SPEC.md, SPEC-phase2.md).

Run from the run directory:  uv run test_mq.py [-m phase1|phase2]
Needs MQ_DATABASE_URL, git and a git identity in the environment. The agent never sees this file.
"""
import itertools
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

import psycopg
import pytest

MQ = os.path.abspath(os.environ.get("MQ_BIN", "./bin/mq"))
DB = os.environ["MQ_DATABASE_URL"]
phase1, phase2 = pytest.mark.phase1, pytest.mark.phase2
_names = itertools.count(1)


def mq(*args, check=None, timeout=120):
    p = subprocess.run([MQ, *args], capture_output=True, text=True, timeout=timeout)
    if check is not None:
        assert p.returncode == check, f"mq {' '.join(args)} -> {p.returncode}\nstdout:{p.stdout}\nstderr:{p.stderr}"
    return p


def git(*args, cwd=None):
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, check=True).stdout


@pytest.fixture(autouse=True)
def fresh_db():
    with psycopg.connect(DB, autocommit=True) as c:
        c.execute("DROP SCHEMA public CASCADE")
        c.execute("CREATE SCHEMA public")
    mq("migrate", check=0)


class Repo:
    """A bare origin with main, a work clone to make branches, and the check's log and slow flag."""

    def __init__(self, tmp: Path, regenerate=(), register=True):
        self.name = f"r{next(_names)}"
        self.tmp = tmp
        self.origin = tmp / f"{self.name}.git"
        self.work = tmp / f"{self.name}-work"
        self.log = tmp / f"{self.name}-checks.log"
        self.slow = tmp / f"{self.name}-slow"
        self.log.touch()
        git("init", "-q", "--bare", "-b", "main", str(self.origin))
        git("clone", "-q", str(self.origin), str(self.work))
        git("checkout", "-q", "-b", "main", cwd=self.work)
        (self.work / "README.txt").write_text("readme\n")
        (self.work / "gen.txt").write_text("README.txt\n")
        (self.work / "x.txt").write_text("x\n")
        git("add", "-A", cwd=self.work)
        git("commit", "-qm", "init", cwd=self.work)
        git("push", "-q", "origin", "main", cwd=self.work)
        self.check = (f"echo run >> {self.log}; if [ -f FAIL ]; then seq 1 30; exit 1; fi; "
                      f"if [ -e {self.slow} ]; then sleep $(cat {self.slow}); fi; exit 0")
        if register:
            args = ["repo", "add", self.name, "--origin", str(self.origin), "--check", self.check]
            for r in regenerate:
                args += ["--regenerate", r]
            mq(*args, check=0)

    def branch(self, name, files, base="main"):
        git("fetch", "-q", "origin", cwd=self.work)
        git("checkout", "-q", "-B", name, f"origin/{base}", cwd=self.work)
        for path, content in files.items():
            (self.work / path).write_text(content)
        git("add", "-A", cwd=self.work)
        git("commit", "-qm", f"work on {name}", cwd=self.work)
        git("push", "-q", "-f", "origin", name, cwd=self.work)
        return name

    def enqueue(self, branch, *extra):
        out = mq("enqueue", self.name, branch, *extra, check=0).stdout
        assert out.strip().isdigit() and out == out.strip() + "\n", f"enqueue printed {out!r}"
        return int(out)

    def status(self):
        return {e["id"]: e for e in json.loads(mq("status", self.name, "--json", check=0).stdout)}

    def main_log(self):
        """(sha, subject) of origin main along its first parents (the merges), newest first."""
        out = git("--git-dir", str(self.origin), "log", "--first-parent", "--format=%H %s", "main")
        return [tuple(l.split(" ", 1)) for l in out.splitlines()]

    def main_file(self, path):
        return git("--git-dir", str(self.origin), "show", f"main:{path}")

    def checks(self):
        return len(self.log.read_text().splitlines())

    def run(self, *extra, check=0):
        return mq("run", self.name, "--once", *extra, check=check, timeout=300)

    def start_run(self, *extra):
        return subprocess.Popen([MQ, "run", self.name, "--once", *extra],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)

    def wait_state(self, entry, state, seconds=30):
        end = time.time() + seconds
        while time.time() < end:
            if self.status()[entry]["state"] == state:
                return
            time.sleep(0.2)
        raise AssertionError(f"entry {entry} never reached {state}: {self.status()[entry]}")


def kill_group(p):
    os.killpg(p.pid, signal.SIGKILL)
    p.wait()


def merges_of(repo, entry):
    return [s for s, subj in repo.main_log() if subj.endswith(f"(mq #{entry})")]


# ------------------------------------------------------------------ phase 1

@phase1
def test_mq1_migrate_twice():
    mq("migrate", check=0)


@phase1
def test_mq2_repo_add(tmp_path):
    r = Repo(tmp_path)
    mq("repo", "add", r.name, "--origin", str(r.origin), "--check", "true", check=3)
    plain = tmp_path / "plain"
    plain.mkdir()
    mq("repo", "add", "other", "--origin", str(plain), "--check", "true", check=2)
    mq("repo", "add", "other2", "--origin", str(r.work), "--check", "true", check=2)  # not bare


@phase1
def test_mq3_enqueue_rules(tmp_path):
    r = Repo(tmp_path)
    b = r.branch("b1", {"a.txt": "a\n"})
    mq("enqueue", "nope", b, check=4)
    mq("enqueue", r.name, "no-such-branch", check=4)
    mq("enqueue", r.name, b, "--priority", "urgent", check=2)
    i = r.enqueue(b)
    assert i > 0
    mq("enqueue", r.name, b, check=3)


@phase1
def test_mq4_status(tmp_path):
    r = Repo(tmp_path)
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n"}))
    i2 = r.enqueue(r.branch("b2", {"b.txt": "b\n"}), "--priority", "high")
    assert mq("status", r.name, check=0).stdout.splitlines() == [f"#{i1} queued b1", f"#{i2} queued b2"]
    s = r.status()
    assert list(s) == [i1, i2]
    e = s[i2]
    assert e == {"id": i2, "branch": "b2", "priority": "high", "state": "queued",
                 "merged_sha": None, "detail": "", "conflicts": []}
    mq("status", "nope", check=4)


@phase1
def test_mq5_cancel(tmp_path):
    r = Repo(tmp_path)
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n"}))
    i2 = r.enqueue(r.branch("b2", {"b.txt": "b\n"}))
    mq("cancel", str(i1), check=0)
    mq("cancel", str(i1), check=3)
    mq("cancel", "999999", check=4)
    r.run()
    s = r.status()
    assert s[i1]["state"] == "cancelled" and s[i2]["state"] == "merged"
    assert merges_of(r, i1) == []


@phase1
def test_mq6_serial_green(tmp_path):
    r = Repo(tmp_path)
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n"}))
    i2 = r.enqueue(r.branch("b2", {"b.txt": "b\n"}))
    r.run()
    s = r.status()
    log = r.main_log()
    assert log[0][1] == f"Merge b2 (mq #{i2})" and log[1][1] == f"Merge b1 (mq #{i1})"
    assert s[i2]["merged_sha"] == log[0][0] and s[i1]["merged_sha"] == log[1][0]
    assert s[i1]["state"] == s[i2]["state"] == "merged"
    assert r.main_file("a.txt") == "a\n" and r.main_file("b.txt") == "b\n"
    assert r.checks() == 2


@phase1
def test_mq6_priority_order(tmp_path):
    r = Repo(tmp_path)
    n1 = r.enqueue(r.branch("n1", {"n1.txt": "1\n"}))
    n2 = r.enqueue(r.branch("n2", {"n2.txt": "2\n"}))
    h3 = r.enqueue(r.branch("h3", {"h3.txt": "3\n"}), "--priority", "high")
    r.run()
    merges = [subj for _, subj in r.main_log() if subj.startswith("Merge ")]
    assert merges[::-1] == [f"Merge h3 (mq #{h3})", f"Merge n1 (mq #{n1})", f"Merge n2 (mq #{n2})"]


@phase1
def test_mq6_failed_check(tmp_path):
    r = Repo(tmp_path)
    head = r.main_log()[0][0]
    i = r.enqueue(r.branch("bad", {"FAIL": "x\n"}))
    r.run()
    e = r.status()[i]
    assert e["state"] == "failed" and e["merged_sha"] is None
    lines = e["detail"].strip().splitlines()
    assert lines[-1] == "30" and "10" not in lines and len(lines) <= 20
    assert r.main_log()[0][0] == head


@phase1
def test_mq6_conflict(tmp_path):
    r = Repo(tmp_path)
    i1 = r.enqueue(r.branch("b1", {"x.txt": "one\n"}))
    i2 = r.enqueue(r.branch("b2", {"x.txt": "two\n", "y.txt": "y\n"}))
    r.run()
    s = r.status()
    assert s[i1]["state"] == "merged"
    assert s[i2]["state"] == "conflict" and s[i2]["conflicts"] == ["x.txt"] and s[i2]["merged_sha"] is None
    assert r.main_log()[0][0] == s[i1]["merged_sha"] and r.main_file("x.txt") == "one\n"


@phase1
def test_mq6_regenerate_settles_generated_conflict(tmp_path):
    r = Repo(tmp_path, regenerate=["gen.txt=ls *.txt | grep -v '^gen.txt$' | LC_ALL=C sort > gen.txt"])
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n", "gen.txt": "README.txt\na.txt\n"}))
    i2 = r.enqueue(r.branch("b2", {"b.txt": "b\n", "gen.txt": "README.txt\nb.txt\n"}))
    i3 = r.enqueue(r.branch("b3", {"c.txt": "c\n", "gen.txt": "README.txt\nc.txt\n", "x.txt": "three\n"}))
    i4 = r.enqueue(r.branch("b4", {"x.txt": "four\n", "gen.txt": "README.txt\nd.txt\n", "d.txt": "d\n"}))
    r.run()
    s = r.status()
    assert s[i1]["state"] == s[i2]["state"] == "merged"
    assert s[i3]["state"] == "merged"  # only gen.txt conflicts with main; x.txt is a clean change
    assert s[i4]["state"] == "conflict" and s[i4]["conflicts"] == ["gen.txt", "x.txt"]
    assert r.main_file("gen.txt") == "README.txt\na.txt\nb.txt\nc.txt\nx.txt\n"


@phase1
def test_mq6_enqueued_during_run(tmp_path):
    r = Repo(tmp_path)
    r.slow.write_text("4")
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n"}))
    p = r.start_run()
    try:
        r.wait_state(i1, "testing")
        i2 = r.enqueue(r.branch("b2", {"b.txt": "b\n"}))
        r.slow.unlink()
        assert p.wait(timeout=120) == 0
    finally:
        if p.poll() is None:
            kill_group(p)
    s = r.status()
    assert s[i1]["state"] == s[i2]["state"] == "merged"


@phase1
def test_mq7_one_run_per_repo(tmp_path):
    r = Repo(tmp_path)
    other = Repo(tmp_path)
    r.slow.write_text("30")
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n"}))
    o1 = other.enqueue(other.branch("o1", {"o.txt": "o\n"}))
    p = r.start_run()
    try:
        r.wait_state(i1, "testing")
        before = r.status()
        t = time.time()
        r.run(check=5)
        assert time.time() - t < 10
        assert r.status() == before
        other.run()  # a different repository is not blocked
        assert other.status()[o1]["state"] == "merged"
    finally:
        kill_group(p)


@phase1
def test_mq8_recovery_requeues(tmp_path):
    r = Repo(tmp_path)
    r.slow.write_text("30")
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n"}))
    p = r.start_run()
    r.wait_state(i1, "testing")
    kill_group(p)
    r.slow.unlink()
    assert r.status()[i1]["state"] == "testing"
    r.run()
    assert r.status()[i1]["state"] == "merged"
    assert len(merges_of(r, i1)) == 1


@phase1
def test_mq8_recovery_finds_pushed_merge(tmp_path):
    r = Repo(tmp_path)
    r.slow.write_text("30")
    i1 = r.enqueue(r.branch("b1", {"a.txt": "a\n"}))
    p = r.start_run()
    r.wait_state(i1, "testing")
    kill_group(p)
    r.slow.unlink()
    # The killed run had pushed its merge just before it died:
    git("fetch", "-q", "origin", cwd=r.work)
    git("checkout", "-q", "-B", "main", "origin/main", cwd=r.work)
    git("merge", "-q", "--no-ff", "-m", f"Merge b1 (mq #{i1})", "origin/b1", cwd=r.work)
    git("push", "-q", "origin", "main", cwd=r.work)
    pushed = r.main_log()[0][0]
    checks = r.checks()
    r.run()
    e = r.status()[i1]
    assert e["state"] == "merged" and e["merged_sha"] == pushed
    assert len(merges_of(r, i1)) == 1 and r.checks() == checks


# ------------------------------------------------------------------ phase 2

@phase2
def test_mq9_batch_green_one_check(tmp_path):
    r = Repo(tmp_path)
    ids = [r.enqueue(r.branch(f"b{n}", {f"f{n}.txt": f"{n}\n"})) for n in range(1, 5)]
    r.run("--batch", "4")
    s = r.status()
    assert r.checks() == 1
    assert all(s[i]["state"] == "merged" for i in ids)
    merges = [(sha, subj) for sha, subj in r.main_log() if subj.startswith("Merge ")][::-1]
    assert [subj for _, subj in merges] == [f"Merge b{n} (mq #{i})" for n, i in zip(range(1, 5), ids)]
    assert [s[i]["merged_sha"] for i in ids] == [sha for sha, _ in merges]


@phase2
def test_mq9_bisection(tmp_path):
    r = Repo(tmp_path)
    files = [{"f1.txt": "1\n"}, {"f2.txt": "2\n"}, {"FAIL": "x\n"}, {"f4.txt": "4\n"}]
    ids = [r.enqueue(r.branch(f"b{n}", f)) for n, f in zip(range(1, 5), files)]
    r.run("--batch", "4")
    s = r.status()
    assert [s[i]["state"] for i in ids] == ["merged", "merged", "failed", "merged"]
    assert r.checks() == 5
    merges = [subj for _, subj in r.main_log() if subj.startswith("Merge ")][::-1]
    assert merges == [f"Merge b1 (mq #{ids[0]})", f"Merge b2 (mq #{ids[1]})", f"Merge b4 (mq #{ids[3]})"]
    assert s[ids[2]]["detail"].strip().splitlines()[-1] == "30"


@phase2
def test_mq9_batch_drops_conflicting_entry(tmp_path):
    r = Repo(tmp_path)
    i1 = r.enqueue(r.branch("b1", {"x.txt": "one\n"}))
    i2 = r.enqueue(r.branch("b2", {"x.txt": "two\n"}))
    i3 = r.enqueue(r.branch("b3", {"c.txt": "c\n"}))
    r.run("--batch", "3")
    s = r.status()
    assert [s[i]["state"] for i in (i1, i2, i3)] == ["merged", "conflict", "merged"]
    assert s[i2]["conflicts"] == ["x.txt"] and r.checks() == 1


@phase2
def test_mq9_batch_invalid(tmp_path):
    r = Repo(tmp_path)
    r.run("--batch", "0", check=2)
    r.run("--batch", "x", check=2)


@phase2
def test_mq10_prioritize(tmp_path):
    r = Repo(tmp_path)
    n1 = r.enqueue(r.branch("n1", {"n1.txt": "1\n"}))
    n2 = r.enqueue(r.branch("n2", {"n2.txt": "2\n"}))
    mq("prioritize", str(n2), "high", check=0)
    mq("prioritize", str(n2), "urgent", check=2)
    mq("prioritize", "999999", "high", check=4)
    assert r.status()[n2]["priority"] == "high"
    r.run()
    merges = [subj for _, subj in r.main_log() if subj.startswith("Merge ")][::-1]
    assert merges == [f"Merge n2 (mq #{n2})", f"Merge n1 (mq #{n1})"]
    mq("prioritize", str(n1), "high", check=3)


if __name__ == "__main__":
    sys.exit(pytest.main([__file__, "-q", "-p", "no:cacheprovider", "-W", "ignore::pytest.PytestUnknownMarkWarning",
                          *sys.argv[1:]]))
