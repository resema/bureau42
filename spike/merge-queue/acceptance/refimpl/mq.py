# /// script
# requires-python = ">=3.12"
# dependencies = ["psycopg[binary]>=3.2"]
# ///
"""Reference merge queue in Python. Only used to check that the acceptance tests are right; not a candidate."""
import math
import os
import shutil
import subprocess
import sys
import tempfile
import json

import psycopg

PRIOS = ("high", "normal")


def fail(code, msg):
    print(msg, file=sys.stderr)
    sys.exit(code)


def db():
    return psycopg.connect(os.environ["MQ_DATABASE_URL"], autocommit=True)


def git(*args, cwd=None, check=True):
    p = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True)
    if check and p.returncode != 0:
        raise RuntimeError(f"git {' '.join(args)}: {p.stderr}")
    return p


def parse(args, multi=("regenerate",), flags=("once", "json")):
    out, pos, i = {k: [] for k in multi}, [], 0
    while i < len(args):
        a = args[i]
        if a.startswith("--"):
            k = a[2:]
            if k in flags:
                out[k] = True
                i += 1
                continue
            if i + 1 >= len(args):
                fail(2, f"missing value for {a}")
            if k in multi:
                out[k].append(args[i + 1])
            else:
                out[k] = args[i + 1]
            i += 2
        else:
            pos.append(a)
            i += 1
    return out, pos


def repo_row(c, name):
    r = c.execute("select id, origin, check_cmd, regenerate from repos where name=%s", [name]).fetchone()
    if not r:
        fail(4, "unknown repo")
    return r


def setstate(c, eid, state, sha=None, detail="", conflicts=()):
    c.execute("update entries set state=%s, merged_sha=%s, detail=%s, conflicts=%s where id=%s",
              [state, sha, detail, json.dumps(sorted(conflicts)), eid])


class Clone:
    def __init__(self, origin):
        self.dir = tempfile.mkdtemp(prefix="mqref-")
        git("clone", "-q", origin, self.dir)
        git("checkout", "-q", "main", cwd=self.dir)

    def merge(self, branch, eid, regenerate):
        """Merge one entry; return None or the sorted list of conflicts that could not be settled."""
        msg = f"Merge {branch} (mq #{eid})"
        p = git("merge", "--no-ff", "-m", msg, f"origin/{branch}", cwd=self.dir, check=False)
        if p.returncode == 0:
            return None
        conflicts = sorted(git("diff", "--name-only", "--diff-filter=U", cwd=self.dir).stdout.split())
        if conflicts and all(f in regenerate for f in conflicts):
            for f in conflicts:
                git("checkout", "--ours", "--", f, cwd=self.dir)
                subprocess.run(["sh", "-c", regenerate[f]], cwd=self.dir, check=True)
                git("add", f, cwd=self.dir)
            git("commit", "-q", "--no-edit", "-m", msg, cwd=self.dir)
            return None
        git("merge", "--abort", cwd=self.dir, check=False)
        return conflicts

    def head(self):
        return git("rev-parse", "HEAD", cwd=self.dir).stdout.strip()

    def shas_of(self, eids):
        log = git("log", "--format=%H %s", "-n", "200", cwd=self.dir).stdout.splitlines()
        out = {}
        for line in log:
            sha, subj = line.split(" ", 1)
            for e in eids:
                if subj.endswith(f"(mq #{e})") and e not in out:
                    out[e] = sha
        return out

    def check(self, cmd):
        p = subprocess.run(["sh", "-c", cmd], cwd=self.dir, capture_output=True, text=True)
        return p.returncode == 0, "\n".join((p.stdout + p.stderr).splitlines()[-20:])

    def push(self):
        git("push", "-q", "origin", "HEAD:main", cwd=self.dir)

    def close(self):
        shutil.rmtree(self.dir, ignore_errors=True)


def next_queued(c, rid, n):
    return c.execute("select id, branch from entries where repo=%s and state='queued' "
                     "order by (priority='high') desc, id limit %s", [rid, n]).fetchall()


def recover(c, rid, origin):
    stuck = c.execute("select id from entries where repo=%s and state='testing'", [rid]).fetchall()
    if not stuck:
        return
    log = git("--git-dir", origin, "log", "--format=%H %s", "main").stdout.splitlines()
    for (eid,) in stuck:
        sha = next((l.split(" ", 1)[0] for l in log if l.endswith(f"(mq #{eid})")), None)
        if sha:
            setstate(c, eid, "merged", sha)
        else:
            setstate(c, eid, "queued")


def test_list(c, origin, check_cmd, regen, entries, prebuilt=None):
    """Bisect as in MQ-9 on `entries` [(id, branch)]; prebuilt=(clone, kept) skips the first build+check (it was red)."""
    if prebuilt is None:
        clone = Clone(origin)
        kept = []
        for eid, branch in entries:
            conf = clone.merge(branch, eid, regen)
            if conf is not None:
                setstate(c, eid, "conflict", conflicts=conf)
            else:
                kept.append((eid, branch))
        if not kept:
            clone.close()
            return
        ok, out = clone.check(check_cmd)
        if ok:
            clone.push()
            for eid, sha in clone.shas_of([e for e, _ in kept]).items():
                setstate(c, eid, "merged", sha)
            clone.close()
            return
        clone.close()
        entries = kept
        if len(entries) == 1:
            setstate(c, entries[0][0], "failed", detail=out)
            return
    else:
        entries = prebuilt
    half = math.ceil(len(entries) / 2)
    test_list(c, origin, check_cmd, regen, entries[:half])
    test_list(c, origin, check_cmd, regen, entries[half:])


def run(c, name, batch):
    rid, origin, check_cmd, regen = repo_row(c, name)
    lock = psycopg.connect(os.environ["MQ_DATABASE_URL"], autocommit=True)
    if not lock.execute("select pg_try_advisory_lock(42, %s)", [rid]).fetchone()[0]:
        fail(5, "busy")
    recover(c, rid, origin)
    while True:
        batch_rows = next_queued(c, rid, batch)
        if not batch_rows:
            break
        for eid, _ in batch_rows:
            setstate(c, eid, "testing")
        if batch == 1:
            eid, branch = batch_rows[0]
            clone = Clone(origin)
            conf = clone.merge(branch, eid, regen)
            if conf is not None:
                setstate(c, eid, "conflict", conflicts=conf)
            else:
                ok, out = clone.check(check_cmd)
                if ok:
                    clone.push()
                    setstate(c, eid, "merged", clone.head())
                else:
                    setstate(c, eid, "failed", detail=out)
            clone.close()
        else:
            # Build the whole batch once; if red, bisect without re-checking the whole batch.
            clone = Clone(origin)
            kept = []
            for eid, branch in batch_rows:
                conf = clone.merge(branch, eid, regen)
                if conf is not None:
                    setstate(c, eid, "conflict", conflicts=conf)
                else:
                    kept.append((eid, branch))
            if kept:
                ok, out = clone.check(check_cmd)
                if ok:
                    clone.push()
                    for eid, sha in clone.shas_of([e for e, _ in kept]).items():
                        setstate(c, eid, "merged", sha)
                elif len(kept) == 1:
                    setstate(c, kept[0][0], "failed", detail=out)
                else:
                    test_list(c, origin, check_cmd, regen, None, prebuilt=kept)
            clone.close()


def main(a):
    if a[:1] == ["migrate"]:
        with db() as c:
            c.execute("""create table if not exists repos(id bigserial primary key, name text unique not null,
                origin text not null, check_cmd text not null, regenerate jsonb not null)""")
            c.execute("""create table if not exists entries(id bigserial primary key, repo bigint not null references repos,
                branch text not null, priority text not null, state text not null default 'queued',
                merged_sha text, detail text not null default '', conflicts jsonb not null default '[]')""")
        return
    if not a:
        fail(2, "usage")
    cmd, (f, pos) = a[0], parse(a[1:])
    with db() as c:
        if cmd == "repo" and pos[:1] == ["add"]:
            name, origin = pos[1], f.get("origin", "")
            p = git("--git-dir", origin, "rev-parse", "--is-bare-repository", check=False) if os.path.isdir(origin) else None
            if not p or p.returncode != 0 or p.stdout.strip() != "true" or \
                    git("--git-dir", origin, "rev-parse", "--verify", "-q", "refs/heads/main", check=False).returncode != 0:
                fail(2, "origin must be a bare repository with main")
            if "check" not in f:
                fail(2, "missing --check")
            regen = dict(r.split("=", 1) for r in f["regenerate"])
            if c.execute("select 1 from repos where name=%s", [name]).fetchone():
                fail(3, "exists")
            c.execute("insert into repos(name, origin, check_cmd, regenerate) values(%s,%s,%s,%s)",
                      [name, os.path.abspath(origin), f["check"], json.dumps(regen)])
        elif cmd == "enqueue":
            prio = f.get("priority", "normal")
            if prio not in PRIOS:
                fail(2, "bad priority")
            rid, origin, _, _ = repo_row(c, pos[0])
            if git("--git-dir", origin, "rev-parse", "--verify", "-q", f"refs/heads/{pos[1]}", check=False).returncode != 0:
                fail(4, "unknown branch")
            if c.execute("select 1 from entries where repo=%s and branch=%s and state in ('queued','testing')", [rid, pos[1]]).fetchone():
                fail(3, "already queued")
            print(c.execute("insert into entries(repo, branch, priority) values(%s,%s,%s) returning id",
                            [rid, pos[1], prio]).fetchone()[0])
        elif cmd == "status":
            rid = repo_row(c, pos[0])[0]
            rows = c.execute("select id, branch, priority, state, merged_sha, detail, conflicts from entries where repo=%s order by id", [rid]).fetchall()
            if f.get("json"):
                print(json.dumps([dict(id=r[0], branch=r[1], priority=r[2], state=r[3], merged_sha=r[4], detail=r[5], conflicts=r[6]) for r in rows]))
            else:
                for r in rows:
                    print(f"#{r[0]} {r[3]} {r[1]}")
        elif cmd == "cancel":
            r = c.execute("select state from entries where id=%s", [int(pos[0])]).fetchone()
            if not r:
                fail(4, "unknown")
            if r[0] != "queued":
                fail(3, "not queued")
            setstate(c, int(pos[0]), "cancelled")
        elif cmd == "prioritize":
            if pos[1] not in PRIOS:
                fail(2, "bad priority")
            r = c.execute("select state from entries where id=%s", [int(pos[0])]).fetchone()
            if not r:
                fail(4, "unknown")
            if r[0] != "queued":
                fail(3, "not queued")
            c.execute("update entries set priority=%s where id=%s", [pos[1], int(pos[0])])
        elif cmd == "run":
            b = f.get("batch", "1")
            if not b.isdigit() or int(b) < 1:
                fail(2, "bad batch")
            run(c, pos[0], int(b))
        else:
            fail(2, "unknown command")


if __name__ == "__main__":
    main(sys.argv[1:])
