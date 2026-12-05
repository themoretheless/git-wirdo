# Agreed work register — 2026-12-05

Baseline: upstream `2e513cf`; core lives in `crates/core`. This register follows
this chat's gap check. Numbered ideas are not a quota of code changes. A task is
closed only with a user-visible path and the stated evidence. Existing completed
features are not new backlog items. Preserve other branches, worktrees and stashes.

## Current delivery

- [x] G-01: fast-forward the clean checkout to upstream; retain all other work.
- [x] G-02: verify selected-stash failures/cancellation at every Git and untracked
  cleanup boundary; retain files/index/refs or a complete discoverable backup.
  Include real filesystem permission/write failures where supported, separately
  label injected failures and platform limits. Do not claim global filesystem atomicity.
- [x] G-03: deterministic fixed-diff and large-render probes, fresh-process first
  terminal frame, input latency and cancel-to-exit; record environment, samples,
  memory and comparable current/base runs. Explicitly describe cache conditions.
- [x] G-04: maintain this prioritized register of agreed gaps and research directions,
  including dependencies, acceptance and limits; do not invent 2000 findings.
- [x] G-05: native ConPTY covers existing-branch/base worktree creation and moving
  a dirty checkout, with independent index/files/registration checks.
- [x] G-06: Conflicts can inspect Base/Ours/Theirs without changing data, including
  absent/binary/symlink entries and narrow terminals; PTY and ConPTY acceptance.
- [ ] G-07: inspect and remove the empty `git-wirdo-live-check` test repository;
  verify absence. Never delete new contents or other repositories.

Order: G-01/G-04 -> G-02 -> G-03 -> G-05/G-06. G-07 is independent.
Each package: format, strict all-target/all-feature Clippy, relevant real Git and
terminal checks. Before merge: complete Linux/macOS/Windows CI for its source.

## Research directions from the accepted plan

P0 protects data; P1 improves daily operations; P2 is separately scoped research.
An existing capability does not prove exhaustive acceptance for every repository.

| Direction | Priority | Current evidence / next criterion |
| --- | --- | --- |
| Files and safe mutation | P0 | Existing restore snapshots; G-02 covers interrupted cleanup and OS failures. |
| Index | P0 | Partial staging and stale checks exist; independently inspect index after each injected failure. |
| Background operations | P0 | Process-tree cancellation/panic recovery exist; G-02 covers operation-specific boundaries. |
| Performance | P1 | Recorded baseline; G-03 fills end-to-end measurement gaps before optimization claims. |
| External refresh | P0 | Transactional refresh/identity regressions exist; keep stale-state gates for mutations. |
| Diff | P1 | Text/binary/Unicode behavior exists; G-03 qualifies large fixed previews and drawing. |
| Line selection | P1 | Visual range staging exists; retain structural-patch limits and exact-diff checks. |
| Search/filter | P1 | Independent live filters exist; G-03 measures real key-to-frame response. |
| Navigation/forms | P1 | Existing narrow/input/Unicode tests; G-05 extends Windows form acceptance. |
| Worktrees | P0 | Branch/base creation, lock/move/removal/recovery exist; G-05 completes native form coverage. |
| Branches | P1 | Occupied-checkout locations and guarded operations exist; audit bulk workflows before adding them. |
| History | P1 | Graph/search/compare/reflog exist; benchmark limits and selection retention remain explicit. |
| Interactive rebase | P0 | Reword/edit/drop/reorder/squash/fixup exist, with bounded linear-history and recovery guards. |
| Conflicts | P1 | G-06 adds read-only three-sided inspection; block mutation is a later separately scoped feature. |
| Stash | P0 | Selected-only private index exists; G-02 expands failure and cancellation evidence. |
| Remotes | P1 | Tracking/publication/pull strategies exist; audit offline/slow-network policies before new interfaces. |
| GitHub | P1 | Guarded PR lifecycle/check summaries exist; second-reviewer live acceptance needs a separate account. |
| Special repositories | P2 | Submodules/sparse/shallow/partial/LFS matrix exists; dedicated interfaces need a concrete scope first. |
| Settings/accessibility | P1 | Atomic per-root settings and terminal escaping exist; retain compatibility and contrast/input checks. |
| Delivery/diagnostics | P0 | Three-OS CI exists; retain exact tested-source verification and report unverified scenarios. |

## Explicit exclusions and deferred choices

Cloud agents, extra accounts, destructive stash clearing and recursive submodule
reset are not silently added. Special-repository UI, arbitrary rebase exec,
merge-preserving/root rebase and block conflict resolution require their own
concrete acceptance scope. No optimization is accepted from noisy unpaired runs.

## Evidence and delivery gates

G-02: `tests/stash_faults.rs` covers 18 error/cancel/process-exit boundaries,
real Git index-lock failure and Unix unlink permission failure. Physical ENOSPC
on an isolated macOS ExFAT image is recorded in `disk-full-2026-12-05.json`;
other filesystems and actual power loss are not qualified. A crash can retain
private index scratch files; original data or a stored stash remains recoverable.
G-05/G-06: real Git and Unix terminal checks passed. Native Windows ConPTY
checks passed in the [three-OS acceptance run](https://github.com/themoretheless/git-wirdo/actions/runs/47452234476).
G-03: the paired release results and platform limits are in
`performance-2026-12-05.json` and the improvement register.
G-07: DELETE returned HTTP 403. The current credential lacks `delete_repo`.
The repository remains empty and present.
