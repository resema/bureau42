# Merge queue — change request (phase 2)

Add to the existing merge queue (`SPEC.md`), without breaking any of its scenarios:

### MQ-9 Batches with bisection: `mq run <repo> --once --batch <n>`
`<n>` is a positive integer; otherwise exit 2. Without `--batch`, the run works
as before (one entry at a time).

The run takes up to `<n>` next queued entries (in MQ-6 order) as a batch, all
`testing`, and handles the batch as follows, then takes the next batch, until
no entry is queued:

1. **Build the candidate:** in one scratch clone at the current `main`, merge
   the batch's entries one after another, in order, each as in MQ-6 steps 2–3
   (its own merge commit and message). An entry that conflicts is aborted, set
   to `conflict`, and left out; the others go on.
2. **Check once** on the candidate. Green: push it to `main`; every entry of the
   batch is `merged` with the sha of its own merge commit.
3. **Red: bisect.** Test a list of entries `L` (on the current `main`):
   - if `L` is green (candidate of `L` built as in 1, then the check), push it
     and all of `L` are `merged`;
   - else, if `L` has one entry, it is `failed` (detail as in MQ-6);
   - else split `L` into a first half (the first ⌈len/2⌉ entries) and a second
     half, test the first half, then test the second half — each on `main` as
     it is at that moment.

   The whole batch that was red is the first `L` to split (it is not checked again).

Example: batch `[1,2,3,4]`, entry 3 makes the check red: check `[1,2,3,4]` red →
check `[1,2]` green, merged → check `[3,4]` red → check `[3]` red, failed →
check `[4]` green, merged. Five check runs; `main` gets 1, 2, 4.

MQ-8 holds for batches too.

### MQ-10 `mq prioritize <id> <high|normal>`
Changes the priority of a `queued` entry. Other states: exit 3. Unknown id:
exit 4. Any other priority value: exit 2.
