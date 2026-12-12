# SPARK — Test Pass 6 acceptance

Status: final portable candidate triggered; **no portable artifact verified yet**. Record the exact candidate commit, workflow run, artifact URL and checksum after successful final build. Do not use an earlier test build. Do not create a public release/tag for this pass.

## Setup

- Windows 11, normal double-click launch, no experimental environment flags. Prefer a spare backed-up exFAT USB and the existing repository catalog; keep a known-good copy of all important files.
- Check the executable SHA-256 against the accompanying .sha256 file. Record OS/WebView version, window size, theme, USB model/capacity and candidate commit. Use 1280×750 as the prior physical baseline; also test narrower window sizes.
- Record Pass / Fail / Not tested for each row with screenshots or short observations, no private raw log uploads to GitHub. Automated results are not physical acceptance.
- For interrupted write/recovery cases use disposable test data on a spare USB. Do not deliberately interrupt writes on a USB containing irreplaceable files.

## Acceptance matrix

| ID | Scenario | Expected result | Physical result |
|---|---|---|---|
| 1A | Startup and normal USB discovery | No gate, eligible exFAT detected; no unsafe media writes; refresh works | Pending |
| 1B | Lock/unlock/delete single and bulk, repeated without restart | Immediate pending feedback; state reconciles promptly; no stuck selection, no stale completion count | Pending |
| 1C | Unplug/replug and switch volumes; scan during operation | No stale action against different drive; correct capacity/state; responsive controls | Pending |
| 2A | Ordinary explicit package install | No duplicate confirmation; visible progress; footer success | Pending |
| 2B | Locked version policy Ask / Keep / Skip; actual conflict | Correct review and exact override, locked archives preserved by default, skipped requests remain selectable | Pending |
| 2C | Cancel, failure, retry, invalid archive / metadata | Clear errors; no false success or silent substitution; safe retry | Pending |
| 3A | Several installs, updates, locks and deletions | SPARK transaction storage consolidated; no new root-level clutter; HMGAPI layout intact | Pending |
| 3B | Historical inventory/transaction migration | Known safe records migrate; ambiguous/partial/unknown files preserved | Pending |
| 3C | Interrupted installation and recovery | Exact reviewed recovery; no overwrite or deletion of unrelated bytes | Pending |
| 4A | Checkbox, lock, trash, edit across four themes | Shared checkbox size; locked icon bright; trash disabled when locked; approved red trash and bottom-fill accent pen motion preserved | Pending |
| 4B | Keyboard focus and reduced motion | Visible focus without clipping; meaningful accessible labels; animation respects reduced motion | Pending |
| 5A | Detail artwork with 3:1 and nonstandard image | Full-width square banner, actual proportions, subtle top shadow | Pending |
| 5B | Install / Add to collection and long release tag | Equal-width horizontal actions; clean picker; no overflow | Pending |
| 5C | Unreleased, mapping error, unavailable pin, disabled repo, busy, no USB | Both actions blocked for invalid package/operation; missing USB alone permits collection; bulk addition rejects any unavailable member | Pending |
| 6A | Create/edit collection, long names, list hover | Readable dialog, full row highlight, compact rows, no irrelevant Sort/View | Pending |
| 6B | Dedicated collection page, Back, USB overlay | Correct top title, no duplicate Back/Add controls, exact return scroll/focus | Pending |
| 6C | Multiple collections with different pins; missing repo/release; restart | Independent pins persisted; missing refs explicit; removal changes collection metadata only | Pending |
| 7A | USB rows with long names, updates, different lock states | Right-aligned lock/trash/checkbox; separate toolbar groups; no redundant state labels | Pending |
| 7B | Nested Contents, multiple expansions, internal toggle | Theme-aware icons; files/logs/folders accessible; same-drive expansion/scroll retained; volume switch resets | Pending |
| 7C | USB sidebar enter/exit repeatedly | Approved 500ms feel; no visible tearing if compositor fix effective; previous main page restored | Pending |
| 8A | Repository edit/delete and diagnostics | Consistent icons; enable state/metadata preserved; Refresh All progress unchanged | Pending |
| 8B | Community linking with nine or more rows and long names | Scrollable review, stationary footer, correct selection count; unchanged preselected; changed/override opt-in | Pending |
| 8C | Cancel or stale review | No silent replacements; exact SHA checked; footer success only after applied | Pending |
| 9A | Synthetic and real diagnostic structures, root and nested exports | Only populated categories; correct NCPU/NWP/STBT/Comfort and split HMG-API categories, rotated files, Car Report, genuine Unknown | Pending |
| 9B | Category page and return, multiple sessions / missing variants | Top-window Back; no capacity/count; independent scrolling; no redundant Open tab; full-path tooltip | Pending |
| 9C | Approximately 9.3MB log; long single line; raw/severity; page jump | Responsive paging; no missing text; small files no pager; full text copy | Pending |
| 9D | Individual, session, category and all-log export | Original bytes and paths preserved; size caps enforced; cancel is non-success; no internal transaction files exported | Pending |
| 10A | Final Windows build and smoke test | Exact candidate passes frontend/Rust tests and release-mode compilation; checksum and artifact available | Pending |

## Automated evidence available before final candidate

- Phase 5 release eligibility: frontend 48997573964 passed.
- Phase 6 navigation: frontend 48997885785 passed.
- Phase 7 tree and lock contract: frontend 48998295891 passed (prior 48998067708 failed obsolete visible lock-label assertion; corrected).
- Phase 8 community review: frontend 48998525079 passed.
- Phase 9 taxonomy: frontend 48999049065 and native 48999049016 passed.
- Phase 9 dedicated log pages: frontend 48999460617 passed.
- Phase 9 bounded viewer and navigation: frontend 48999688142 passed at original 400-line/65,536-unit budget. Increased 2,000-line/524,288-unit budget passed frontend 49000049486.
- Physical timing, animation and rendering performance are unmeasured. Real previous diagnostic ZIP was not re-opened during these commits; synthetic fixtures reflect documented filenames/structure.
- Final candidate build and artifact: pending. Do not treat this matrix as results.

## Outside this test pass

Self-updater, final distribution/signing/trust policy, Debian packaging/validation, and manifest-defined log taxonomy in 1.1 remain separate.
