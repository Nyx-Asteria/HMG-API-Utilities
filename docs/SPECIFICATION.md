# SPARK — Windows and Debian 1.0 specification

Status: agreed product baseline, implementation not started. Updated 2026-12-03. Later decisions below supersede earlier cleanup and navigation proposals.

## Scope and architecture
Standalone Windows x64 and Debian x86-64 desktop companion for managing published packages, repositories, removable media and diagnostic exports. Tauri/Rust/lightweight web frontend; use NUDL GUI as visual and architecture reference, subject to license compatibility. Prefer portable single executable; no local server, runtime service, required telemetry or forced application updates. Keep shared application logic platform-independent; isolate removable-media detection, filesystem operations, packaging and updater installation behind platform-specific adapters. GitHub Actions validation and releases. No firmware downloads, head-unit installer or exploitation, community website, registry hosting, manifest studio or initial macOS implementation.

Five sidebar pages: Package Hub, Repositories, USB Browser, Log Export, Settings. Collections is a secondary Package Hub tab. Kia default, Hyundai Light, Hyundai Dark, Genesis themes independent of vehicles and sources. Follow NUDL GUI typography, spacing, dialogs and controls.

## Package Hub
Icons, Previews and List views; independent selection checkbox and details navigation in all modes. Bulk selection resolves preferred published release for each package. Details show name, icon, author, source, description, screenshots, compatibility/dependencies where supplied, available/downloaded versions and update status. Release dropdown defaults to preferred release; selection changes changelog, date and asset details. Allow download of any recognized published release; deliberately older builds automatically lock at the individual package level. Preferred build downloads unlocked. Do not downgrade or guess ordering when ambiguous.
Preferences: latest stable, latest prerelease (clarify whether stable fallback is desired), newest published release by source commit ancestry. Per-package override. Resolve tags to commits, compare ancestry, surface divergent histories; never treat unpublished commits as releases. GitHub release assets authoritative; identify actual package contents, not arbitrary assets. Progress, cancellation, retry, failure reporting, individual and bulk downloads.

## Sources and manifests
First launch empty: no mandatory or default repositories. Add individual GitHub URL, local manifest or remote manifest; coexistence, enable/disable, inspect provenance, refresh one/all, remove without deleting downloads. Persist locally removed manifest entries across refresh. Deduplicate sources and packages; retain metadata provenance and ordering. Data-only manifests, never execute supplied code. Schema and ordering rules remain open pending examples/research.
Metadata fields: package identity/name, repository URL, icon, tile, preview, author, description, compatibility, dependencies, collections; optional distribution hints. Proposed fallback: validated package metadata for identity, repository name for display, owner for author, repository description, recognized artwork or generic icon, generated tile, omit missing preview. Do not infer compatibility. Cache metadata; label stale results; distinguish unavailable repo, no releases, no compatible assets, network failure, rate limits and invalid data.

## Collections
Pinned tested versions or rolling release preferences; manifest-supplied and user-created collections. Review resolved members before downloading; report conflicts and missing compatibility rather than inventing it. Add to collection button on Package Hub uses selected packages, opens dialog to create new or choose existing collection; deduplicate members.

## Media and distribution
Normal download destination is selected removable exFAT media with upstream-defined nested directory structure. No arbitrary destination for package downloads; internal staging/cache permitted. Discover/refresh drives, show label/capacity/free space, detect disconnect and validate volume identity before writes. Never format. Initial package destination is HMGAPI/updates/ (confirmed by user and PPS packaging evidence); coexistence behavior still requires verification.
Separate package (catalog entry), release (publisher release), asset (download), package (individual installable artifact), and stored build (package + version + digest). Support standalone package, wrapper archive, nested directory archive, multi-package bundle and releases with multiple assets. Inspect in staging, preserve signed package bytes, never execute asset contents, reject traversal/unsafe links and bounded extraction violations. Identify package identity, version, filename, size, integrity, channel and update availability; recognize externally downloaded packages when evidence permits. Unknown files untouched. Required supplementary files and ambiguous assets require explicit review; no blind folder merges.
Review per-package transfer plan for bundles; identical hashes skip, same version/different hashes conflict, overlapping bundles deduplicate. Never silently downgrade or replace unrelated components. Preserve publisher signatures; do not bypass signing checks. Publisher-provided checksum/signature verification must be distinguished from local SHA-256 transfer verification.

## USB build lifecycle
Multiple versions may coexist only in a manner compatible with actual upstream naming and discovery rules; do not invent a path or assume simultaneous installability.
- Update or Update All: replace the superseded unlocked package only after verified successful transfer; locked package remains byte-for-byte unchanged and updated build is added separately.
- Manual older release download: add alongside and automatically lock the older build.
- Lock protects exact build from delete, cleanup, overwrite, replacement; never blocks newer/older downloads or update notifications. Unlock restores normal management.
- No configurable cleanup policy required for 1.0; explicit update rules above supersede earlier proposals.
- Persist locks in application-owned versioned USB manifest, portable across machines and restarts. App-enforced only, not OS permissions. Corruption/missing metadata must not authorize destructive changes.
- Stage, verify free space and destination identity, transfer and verify, commit inventory, then remove superseded unlocked build. Interrupted operations must not expose partial packages as valid. Unknown files untouched. If upstream cannot support coexistence, stop and document options before implementing.

## Log Export
1.0: discover recognized log-related files using evidence-backed path/pattern registry across HMG-API and packages. Include system/package/session logs, crashes and recognized diagnostics. Select files/categories/sessions or all recognized logs; export ZIP to user-selected file, preserve relative paths, organize by vehicle/date/package/session where available, include export manifest. Originals unchanged. Do not sweep unrelated files or firmware dumps into archives. Show discovered files before export. Advanced viewer, search, redaction and analysis are later features requiring independent review.

## Settings and state
Theme, default display mode, release preference/overrides, refresh behavior, internal cache location/management, log export location, confirmation preferences, app version, repository/docs/issues and manual app update check. SPARK self-update is in 1.0 scope: independent stable/prerelease/commit preference, optional startup checks, manual check, release notes, explicit approval, authenticated update verification, staged portable executable replacement, restart, rollback and preservation of user data. No silent installation. Release signing/trust and updater recovery must be verified before enabling replacement. Persist sources, manifests, removed entries, preferences, caches and schema versions; atomic writes/recovery. USB inventory and locks on USB. No user-facing arbitrary package download folder or cleanup policy.

## Roadmap
0. Evidence audit and license/reuse review; do not finalize integration until verified.
1. Tauri foundation, themes, navigation, persistent state.
2. Sources, manifest imports, GitHub release discovery/cache, display modes/details, release resolution.
3. Media inventory, normalization, downloads, integrity, locking/update transaction safeguards.
4. Collections.
5. Log export.
6. Native Windows tests, drive removal/interruption, locking, coexistence, source errors, exports, documentation, CI and release.
Future modular Tools page: dump explorer, ODEX/DEX tools, APK/icon inspection, dump comparison, advanced logs and integrity tools; each requires separate design review.

## Acceptance gates
Empty first launch; independent selection/details; release dropdown/changelog; manual older auto-lock; locked update preserves exact hash; unlocked update only replaces after verification; bulk updates independent; duplicate and conflicting bundle fixtures; disconnected/replaced drive, insufficient space, interrupted copy, malformed archive, corrupt manifest, unknown files, stale API cache, manifest removal tombstones, divergent commit ancestry, export originals unchanged. Native Windows and Debian testing mandatory before release. No actual package convention is asserted by this specification.

## Terminology and manifest export update
Package Hub replaces the former hub name. Use package throughout application-facing text. Repositories includes an integrated manifest builder, individual repository export and aggregate export of all repositories. See [SPARK-MANIFEST.md](SPARK-MANIFEST.md). Existing architecture distinctions remain: catalog package, published release, asset, installable artifact and stored build.

## Debian first-class target (2026-12-04)
Windows and Debian x86-64 are both 1.0 targets. Debian 12 (bookworm) is the provisional build baseline; newer Debian releases require native testing. Linux CI compiles and tests against Debian 12 WebKitGTK 4.1, GTK3 and portal dependencies. Initial CI output is an unbundled ELF executable requiring system libraries, not a portable AppImage or installable deb. Final Debian packaging and distribution format remain open; prefer a .deb with declared dependencies, optionally a portable build if verified. USB discovery should use a platform adapter (Windows volume APIs / Linux mount and block-device metadata); no root requirement for ordinary mounted exFAT media, no automatic mounting, no formatting. Self-update must distinguish managed package installs from user-writable portable binaries; do not overwrite package-manager-owned files. Keep native launch, low-resource behavior and actual removable-media tests as release gates.
