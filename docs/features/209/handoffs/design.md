# Handoff: Design #209

## State

- ADR-0065 (proposed) replaces ADR-0064 as a whole. ADR-0063 and ADR-0064 are
  unchanged. Decisions 1 to 7 keep their numbers; 8 and 9 are new.
- Check finding 1 is fixed in ADR-0065 and arc42 3, 5, 6 and 8: PR #207 is not
  on the default branch, this feature adds the author check and the "left
  alone" item, and recorded work keeps its stored text when its issue is edited.
- Check finding 2 (order against features 188 and 201) is **not fixed**: it is
  about `stories.toml`, which Design may not change. The proposed wording is
  under Next.
- `stories.toml` and `feature.md` are unchanged. `feature.md` still says that
  #207 is merged before this is built; ADR-0065 does not rely on that.
- No code, test or requirement changed. Nothing was run or tried.

## Assumptions

- ASSUMPTION: the owner is the owner part of `owner/name`. This does not fit a
  repository of an organisation: there, no issue would count as the owner's.
- ASSUMPTION: recorded work goes on with its stored text when someone else edits
  the issue, also work no step has started on.
- ASSUMPTION: such an edit raises the "left alone" item too, and the item says
  that the work keeps its recorded text.
- ASSUMPTION: the item is not raised again after the owner answers it, until an
  adoption or an accepted intake.
- ASSUMPTION: GitHub's API gives, for one issue, the body's edit history with
  editor and time, and title renames with actor and time. Not checked.
- ASSUMPTION: `gh` on the owner's host is logged in as someone who may read
  that history.
- ASSUMPTION: `b42 adopt` also replaces the stored text of recorded work whose
  text no step has taken; work whose text was taken keeps it.
- ASSUMPTION: a bug whose run was refused before it was recorded counts as not
  started. A daemon that dies between the mark and the run leaves it fixed.
- ASSUMPTION: an open issue that is not accepted counts as open for the monitor
  and Accept, also when it carries their marker.
- ASSUMPTION: a stranger's change ends the adoption even if undone or followed
  by the owner's edit.
- ASSUMPTION: invisible format characters are shown too, not only control
  characters.
- ASSUMPTION: features 188 and 201 are planned, unbuilt and change the files
  the Check finding names. Their plans are not in this checkout.

## Owner answers

- Owner's note on the rerun (the Check findings): say that PR #207 is not on the
  default branch and that this feature adds the check and the item; say what
  happens to recorded work; order the shared files against features 188 and 201.

## Next

For the owner, at T1 or T2:

- A stranger's later edit does not stop work already recorded. It runs on the
  text recorded before.
- "Adopting again takes the new text" holds only until the lane takes the text.
  A bug starts at once, so it usually keeps the text first recorded.
- A step's container can reach GitHub, so an agent can read a stranger's later
  edit or comment there on its own. This design does not prevent it.
- An issue that is not accepted but carries a marker of the monitor or Accept
  holds back their own bug issue until it is closed or adopted.

For Cut, `stories.toml` needs these changes before Build:

- Cite ADR-0065 where it cites ADR-0064; the decision numbers are the same.
- `s3`: the item says that recorded work keeps its text. Add a test: a recorded
  issue edited by someone else keeps its copy and raises one item.
- Order per shared file (ASSUMPTION: 188 and 201 go first, as 179 does, because
  this plan's specs can be written to keep their changes without knowing them
  in detail):

| Shared file | First | Then in #209 |
| --- | --- | --- |
| `b42-store/tests/schema.rs` | 179, 188, 201 | `s1` |
| `b42-bug/src/lane.rs` | 179, 188, 201 | `s5`, `s3` |
| `b42-bug/src/store.rs` | 179, 188, 201 | `s5` |
| `b42-bug/src/ports.rs` | 179, 188, 201 | `s3` |
| `b42-bug/src/fakes.rs` | 179, 188, 201 | `s5`, `s3` |
| `b42-wire/src/github.rs` | 179, 188, 201 | `s3` |
| `b42-wire/src/lib.rs` | 179, 188, 201 | `s3` |
| `b42-wire/src/daemon.rs` | 179, 188, 201 | `s3` |
| `b42d/src/main.rs` | 179, 188, 201 | `s3` |
| `b42/src/main.rs` | 179, 188, 201 | `s4` |

- Add to the specs of `s1`, `s3`, `s4` and `s5`: "Starts after features 179,
  188 and 201 are merged. What they added to the files of this story stays:
  their tables, states, trait methods, commands and tests." In `s1`, the
  migration number follows theirs.
- `s2` shares none of these files and need not wait.
- The order between 179, 188 and 201 is not set here. If the owner wants #209
  before 188 or 201, their plans must take this order the other way round.

For Build:

- If #207 is on the default branch by then, keep one author check and one item.
  Add the title to its check if it watches the body only, and move its filter
  out of the listing behind `open_bugs`. If it brought a requirement that
  repeats SYS-157, keep one and deprecate the other.
- The fake GitHub needs authors and change histories.
