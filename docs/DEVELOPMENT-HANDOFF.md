# Development handoff — 2026-12-03
Authoritative product requirements: [SPECIFICATION.md](SPECIFICATION.md).
Status: Phase 0 started; no application code or native tests yet.

## Observed evidence
- Utilities main initially contained README.md and LICENSE only.
- [NUDL GUI 1.0.0](https://github.com/Nyx-Asteria/nudl-GUI/tree/1.0.0): desktop/ui contains index.html, theme.css, shell.js, browser.js, downloads.js, external.js, library.js, usb.js. desktop/src-tauri contains Cargo.toml, build.rs, icons, src and tauri.conf.json. CI includes desktop-engine.yml, native-desktop.yml and publish-desktop.yml. Reference architecture confirmed by directory inspection only. Check license compatibility before copying code: NUDL GUI LICENSE size 35149 bytes, Utilities LICENSE size 1062 bytes; review actual terms and obtain approval for any license change. Do not copy incompatible code.
- [Phone Projection Scaling releases](https://github.com/Nyx-Asteria/Phone-Projection-Scaling/releases): v1.0.0 publishes phone-projection-scaling-1.0.0-hmgapi-usb.zip (10665 bytes), -nemesis-package.zip (14508), -nemesis.zip (15539), .zip (10469), SHA256SUMS (439). All have SHA-256 digests in GitHub metadata. v1.0.0-rc.1 publishes plain ZIP and separate .sha256. Asset names and sizes observed, archive internals not verified. Standalone TBT returned an empty release list; WCP and CPUL responses did not parse as release arrays, so no conclusions about their availability.
- Connector supports text responses but not binary release asset downloads. Archive inspection needs a suitable local test environment and samples.

## Proposed architecture (not implementation)
Platform-neutral catalog, source/cache, release resolver, asset classifier, archive inspector, package identity, transfer planner, portable inventory and diagnostic registry. Windows media adapter isolated. UI must not decide file deletion or infer package identity. Use synthetic fixtures for pure logic and native tests for filesystem behavior.
Treat source/release/asset/package/build as separate entities. Preserve hashes and signatures, validate publisher metadata where available, do not execute downloaded code. For ambiguous bundles show a review instead of guessing.
No exploit or head-unit installer development.

## Outstanding Phase 0
1. Review NUDL GUI license and theme/desktop source; establish reuse boundaries.
2. Gather actual package format and documented USB directory examples from upstream and diverse publishers; verify archive contents, IDs, versions, multiple-version coexistence and supported signatures with read-only inspection.
3. Gather supported diagnostic paths and log export fixtures.
4. Obtain example repository manifests and ordering conventions; design import adapters and fallback precedence. No schema committed yet.
5. Decide prerelease-only vs stable fallback semantics, ambiguous history UI, and coexistence handling if filenames collide.
6. Establish acceptance fixtures, then bootstrap Tauri foundation. No actual USB writes until verified conventions and tests.

## CI policy (2026-12-04)
Routine development commits no longer trigger native builds. Lightweight frontend checks run only for JS/test/workflow changes; artwork, CSS and documentation-only pushes do not trigger CI. Windows and Debian full native tests + release-mode preview artifacts run on explicit workflow_dispatch (deliberate development checkpoints) or version tags (v* or digit-prefixed). Both platforms must pass for the same release commit before publication; tagging is not publication authorization. Do not tag solely to trigger CI. Each native workflow caches Cargo dependencies and build intermediates using platform-specific cache keys. All workflows cancel superseded runs within their own workflow/ref group; different tags and platforms remain independent. Existing pre-policy runs are not retroactively canceled by this configuration. Batch several related commits before native validation, but validate important changes (especially filesystem/transfer, updater, platform-specific work) before proceeding to dependent operations. Keep last validated commit and test results in handoffs. Manual workflows are available via GitHub Actions or gh workflow run windows.yml --ref main and gh workflow run debian.yml --ref main. Connector currently has no workflow dispatch/cancel action; use user-operated GitHub controls for explicit checkpoints if necessary. No actual release publication is configured by this change.
