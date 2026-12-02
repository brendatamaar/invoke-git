# F1 area C — notices and banners: findings

Model: `notices.qnt` (Quint 0.25.1, Apalache 0.47.2, OpenJDK 17). Exploratory, not a CI model.
Checked against commit `2c212fa`. Core logic replayed by a temporary test
(`crates/core/tests/tmp_notice.rs`, run with `cargo test -p invoke-core --test tmp_notice`, then deleted).
App logic (`crates/app`) was **replayed by reading, not run** (headless VPS; `app` is never built here).

Commands:

```bash
quint typecheck notices.qnt
quint run --invariant <name> --max-samples 10000 --max-steps 30 --seed 1 --mbt notices.qnt
timeout 1200 quint verify --apalache-version 0.47.2 --invariant <name> --max-steps 8 notices.qnt
```

Note: for a violation, `quint verify --out-itf` crashes in Quint 0.25.1 while converting Apalache's trace
(`TypeError: Cannot read properties of undefined (reading '#bigint')`), so the saved `verify-*.itf.json` traces
are Apalache's own `violation1.itf.json`. `run-*.itf.json` were written by `quint run --mbt` and name each action.

## Results per invariant

| # | Invariant | `quint run` (10 000 × 30, seed 1) | `quint verify` (Apalache 0.47.2) | Finding |
|---|---|---|---|---|
| I1 | `errorStaysUntilDismissed` | **violation** (26 steps, `run-errorStaysUntilDismissed.itf.json`) | timeout at 1200 s (in step 9; no violation through step 8) | C2 |
| I2 | `dismissedStaysGone` | ok | ok (bound 8) | held |
| I3 | `noticeOnlyForUserOps` | ok | ok through step 7 (batch hit 1500 s timeout in step 8) | held |
| I4 | `successOnlyForSucceeded` | ok | ok through step 7 (batch hit 1500 s timeout in step 8) | held |
| I5 | `firstCollisionQuiet` | ok | ok through step 7 (batch hit 1500 s timeout in step 8) | held |
| I6 | `secondCollisionReported` | ok | ok through step 7 (batch hit 1500 s timeout in step 8) | held |
| I7 | `retryNotStranded` | ok | ok through step 7 (batch hit 1500 s timeout in step 8) | held |
| I8 | `readBannerClearsOnRecovery` | **violation** (10 steps, `run-readBannerClearsOnRecovery.itf.json`) | **violation** (6 steps, `verify-readBannerClearsOnRecovery.itf.json`) | C1 |
| I9 | `readBannerShownWhileFailing` | **violation** (23 steps, `run-readBannerShownWhileFailing.itf.json`) | **violation** (5 steps, `verify-readBannerShownWhileFailing.itf.json`) | C3 |
| I10 | `lockBannerFollowsCondition` | ok | ok through step 7 (batch hit 1500 s timeout in step 8) | held |
| I11 | `successCanLeave` | ok | ok through step 7 (batch hit 1500 s timeout in step 8) | held |
| I12 | `successStaysWhileHovered` | ok (random walk did not reach 2 consecutive hovered successes); **disproved by directed witness** `hoverOverwrittenWitnessTest` (12 steps) | not run (needs 12 steps) | C4 |

*(Model and core replay authored by Claude Opus 5.5; final sweep results, C4 directed witness, and core replay re-verification completed by Gemini 4 Neon.)*

## Findings

### C1. The "repository could not be read" banner appears after reads recover, and stays

- **Invariant** (`readBannerClearsOnRecovery`): once a read succeeds, the read-failed banner is gone
  (repo_view.rs: "a failed read lasts only while it is true"; DECISIONS 2026-12-01: a read that fails
  in the moment an editor holds the lock must not flash a banner).
- **Tool and status:** disproved. `quint verify` found a 6-step counterexample
  (`traces/verify-readBannerClearsOnRecovery.itf.json`); `quint run` also (`traces/run-readBannerClearsOnRecovery.itf.json`).
- **Counterexample in code terms:**
  1. Shell: `Event::ReadFailed { read }` for the newest read → `step` sets `freshness = Failed`,
     `notice = Some(Notice::ReadFailed)` (`crates/core/src/step.rs:374-381`).
  2. Same batch: `Event::DiskChanged` → `request_read`, `freshness = Pending`.
  3. Flush: `RepoView::session_changed`: `failing = Failed || notice is ReadFailed` = true →
     `read_failed.set(true)` arms the 2 s `Linger` timer (`crates/app/src/repo_view.rs:835-842`, `linger.rs:28-54`).
  4. Shell: `Event::StateRead` for that read → `apply_read` sets `freshness = Fresh`; the notice is **not**
     touched (`step.rs:603-623`).
  5. Flush: `failing` is still true, because `state.notice` is still `ReadFailed` → `Linger::set(true)` keeps the timer.
  6. The timer fires: `read_failed.shown = true`; `render` draws "The repository could not be read."
     (`repo_view.rs:1365-1380`), with a healthy, fresh snapshot. It stays until the user presses Dismiss or
     another notice replaces the core's notice.
- **Replay:** core half **confirmed by a run** (`read_failed_notice_outlives_a_good_read`: after `ReadFailed`,
  `DiskChanged`, `StateRead`, `freshness == Fresh` and `notice` is still `Some(ReadFailed)`; test passed, so the
  state is reachable). App half **confirmed by reading only** (`failing` includes `notice is ReadFailed`;
  nothing else clears it).
- **User impact:** the one-off read failure the 2 s grace was added for still produces an error banner, and it no
  longer goes away by itself even though the repo reads fine.
- **Proposed classification:** policy → Quint (notice lifecycle across events). The one-step half
  ("a successful newest read leaves no `ReadFailed` notice") could also be a Bend decision law.

### C2. Dismissing the success banner also removes an error the user has not dismissed

- **Invariant** (`errorStaysUntilDismissed`): an error, refusal or cancel stays on screen until the user
  dismisses it; a later success does not take it away (DECISIONS 2026-12-01).
- **Tool and status:** disproved by `quint run` (`traces/run-errorStaysUntilDismissed.itf.json`, 26 steps, found
  in 9 s). `quint verify --max-steps 10` (the shortest counterexample needs 10 steps) did not finish in
  1200 s (stopped in step 9); recorded as a timeout.
- **Counterexample in code terms** (shortest form):
  1. A read lands (`apply_read`), the user presses Fetch → `enqueue`, `dispatch` starts it; flush:
     `finishing_op = Some(fetch)`.
  2. The user does something refused (e.g. an empty selection) → `refuse_because` → `Notice::Refused`; flush:
     `stays_until_dismissed` → `stuck = Some(Refused)`, the warning banner shows.
  3. Shell: `OpFinished(fetch, Succeeded)` → `Notice::OpEnded { Succeeded }`; flush: `finished` →
     `show_success("Fetched origin")`. Both banners are on screen; `stuck` is kept (as intended).
  4. The user presses **Dismiss on the success banner** (`"success-dismiss"`, `repo_view.rs:1702-1704`) →
     `RepoView::dismiss` (`repo_view.rs:1316-1324`) clears `stuck` as well, and sends `NoticeDismissed`.
  5. The refusal is gone although the user never dismissed it.
- **Replay:** **confirmed by reading only**: both Dismiss buttons call the same `RepoView::dismiss`, which sets
  `self.stuck = None` and `clear_success()` together.
- **User impact:** clicking Dismiss on a "Fetched origin" banner silently throws away an unread error or refusal
  shown above it.
- **Proposed classification:** policy → Quint (which user action ends which banner).

### C3. A failed read that lasts is hidden while an error is stuck, or after a branch-panel action

- **Invariant** (`readBannerShownWhileFailing`): reads that keep failing stay visible after the grace period,
  unless the user dismissed that notice (DECISIONS 2026-12-01, `Linger`: "a read that keeps failing still shows").
- **Tool and status:** disproved. `quint verify` 5-step counterexample (`traces/verify-readBannerShownWhileFailing.itf.json`);
  `quint run` also (`traces/run-readBannerShownWhileFailing.itf.json`).
- **Counterexample in code terms:**
  1. A refusal → `Notice::Refused`; flush: `stuck = Some(Refused)`.
  2. Shell: `ReadFailed` for the newest read → `freshness = Failed`, `notice = ReadFailed`.
  3. Flush: `read_failed.set(true)` arms the timer; the timer fires → `read_failed.shown = true`.
  4. `render` (`repo_view.rs:1365-1380`): `match &self.stuck { Some(..) => the refusal, None => ReadFailed }`;
     there is one notice slot and `stuck` wins, so "The repository could not be read." is never drawn while
     the reads keep failing.
  A second path (found by `quint run`): `BranchPanel::deliver` (`branch_panel.rs:268-273`) and `CommitBox::commit`
  (`commit_box.rs:247`) send `NoticeDismissed` before their own event; that clears the core's `ReadFailed`
  notice while `freshness` stays `Failed`, so the banner disappears though the reads still fail and the user did
  not dismiss it.
- **Replay:** **confirmed by reading only** (render code and `NoticeDismissed` handling, `step.rs:353`).
- **User impact:** a repository that cannot be read shows a stale refusal (or nothing) instead of the read error,
  so the user does not learn why the view stopped updating.
- **Proposed classification:** policy → Quint. Needs a decision first: which banner wins when an error is stuck
  and reads fail (see "What was missed").

### C4. A new success banner under the pointer leaves after 5 s while the pointer is on it

- **Invariant** (`successStaysWhileHovered`): the success timer restarts while the pointer is on the banner, so
  it does not vanish under the pointer (DECISIONS 2026-12-01).
- **Tool and status:** `quint run` (10 000 × 30) did not reach two consecutive network successes under one hover (`ok`); disproved by directed witness `run hoverOverwrittenWitnessTest` (`quint test --main notices notices.qnt`, 12 steps, passes).
- **Counterexample in code terms:**
  1. A network op succeeds → `show_success`; the pointer enters → `hover_success(true)`: `success_hovered = true`,
     timer dropped.
  2. A second network op succeeds while the pointer is still there → `show_success` (`repo_view.rs:1278-1283`)
     sets `success_hovered = false` and arms the 5 s timer.
  3. The element `"success-banner"` keeps its id and stays under the pointer, so gpui sends no new
     `on_hover(true)`; when the pointer finally leaves, `hover_success(false)` returns early
     (`hovered == self.success_hovered`).
  4. The timer fires while the pointer is on the banner → `clear_success`.
  The same happens after Dismiss/timer and a new banner drawn under a still pointer.
- **Replay:** **confirmed by reading only**; it relies on gpui calling `on_hover` only when the hover state of an
  element changes (no event for an element that stays hovered). Not checked on Windows.
- **User impact:** small: a banner being read can disappear under the pointer when two network ops finish
  within 5 s.
- **Proposed classification:** drop or policy → Quint at low priority (pure UI timing; a fix is
  `show_success` keeping `success_hovered` when the pointer is on it).

## Held within the bounds

- `dismissedStaysGone`: a notice the user dismissed never comes back (no banner until the core makes a new notice).
- `noticeOnlyForUserOps`: no notice and no success banner for an op the user did not start (a retry is the user's
  own stage).
- `successOnlyForSucceeded`: a success banner only for an op that finished `Succeeded`.
- `firstCollisionQuiet` / `secondCollisionReported`: a first `PreconditionChanged` on a whole-file stage shows
  nothing and is queued once more (`OpQueue::retry`); a successful retry shows nothing; a second collision ends
  in `Notice::OpEnded { Failed(PreconditionChanged) }`, which the app keeps as `stuck`. (Already covered on the
  Rust side by `crates/core/tests/stage_props.rs` around line 406.)
- `retryNotStranded`: `OpQueue::retry` always names an op that is queued or running (the UI cannot cancel a stage).
- `lockBannerFollowsCondition`: the lock banner (`SyncStrip::lock_held`) is shown only while `lock_to_offer`
  holds and goes when it clears.
- `successCanLeave`: a success banner always has a way out (armed timer, or the pointer on it).

## What was missed (unwritten rules)

1. **Dismiss is per view, not per notice.** `RepoView::dismiss` clears the stuck notice, the success banner and,
   through `NoticeDismissed`, the core's notice, whatever banner the click was on. So the notice banner's Dismiss
   also hides a success banner and the sync strip's push-rejected banner (`Notice::PushRejected`, whose own Dismiss
   is `"rejected-dismiss"` in `sync_view.rs:517`). Rule to write: "Dismiss on a banner ends only that banner."
2. **The core keeps one notice, "newest wins"** (`state.rs:27`), and the "stays until dismissed" rule exists only in
   the app (`RepoView::stuck`). Trace validation of the core alone cannot check DECISIONS 2026-12-01. Decide whether
   the core should own it (e.g. a sticky notice plus the newest).
3. **Lifetime of `PushRejected` is not stated.** It is not stuck (`stays_until_dismissed` excludes it), so any later
   notice ends the sync strip's rejected banner, including a stage that succeeds, and so does the
   `NoticeDismissed` that `BranchPanel::deliver` and `CommitBox::commit` send before every request.
4. **Precedence of banners is not stated.** One notice slot: a stuck error hides a lasting read failure (C3).
5. **`ReadFailed` has no defined end in the core.** Nothing but `NoticeDismissed` or a newer notice clears it (C1).
6. **Several refusals in one step keep only the last.** `dispatch` loops with `continue` after `refuse_because`
   (`step.rs:832-…`), so two queued requests refused on one fresh read overwrite each other before any observer
   runs. Not modelled (dispatch refusals left out); found by reading.
7. **Hover can outlive the banner element.** If the pointer is on the success banner and the element stops being
   drawn (a `Success::Committed` whose review is no longer offered, or the tab is switched), gpui sends no
   `on_hover(false)`, so `success_hovered` stays true with no timer and the banner can come back later. Open: depends
   on gpui; not modelled.
8. **`finishing_op` is not cleared on a rejected push** (it waits for `OpEnded`); harmless today because the next
   running op replaces it.

## Model limits

See the coverage record in `notices.qnt`: no commits, hunks, rebase or conflict flow; only the newest read; one
refusal value; timers as events; the three observers as one flush step. `MAX_OPS = 3`.
