# SPARK foundation — 2026-12-04

SPARK = Software Package Administration & Repository Kit. Existing repository name remains unchanged until owner renames it. Product SPARK; executable SPARK.exe; FIZZY 1.0. This document supersedes earlier working-name and manifest assumptions.

## Publisher metadata
Optional root file named exactly Spark-Manifest.json. A source without it works using internally synthesized metadata; publisher metadata supplements rather than replaces content validation. One repo can define multiple independently presented packages. Each can have independent release resolution, metadata, package identity and asset mappings. Define release ZIP layouts, nested member paths, multiple packages per asset and multiple assets per release. Optional release-specific manifests can express historical layouts. External aggregate manifests, collections and internal/USB state remain distinct roles. All manifests data-only. Exact schema, ordering and matching rules remain open pending evidence. No deep linking in initial scope.

## Foundation
New independently authored Tauri 2/Rust shell with five pages and four palettes matching the established design direction. Native window decorations for initial preview; no final icon or custom titlebar yet. Persistent theme, view, release preference stored under app config dir; default stable is provisional. Rust checks values/schema, uses staged settings replacement, refuses corrupt existing settings. Frontend disables settings when persistence unavailable. No preconfigured sources, fake inventory or network/USB actions. Empty repositories, USB and log views intentionally indicate unavailable features.

CI builds a Windows executable and runs settings tests; no release publication. Native runtime/visual verification required. Pin generated Cargo.lock after first successful resolution. WebView2 required on target Windows system.

## Next
Verify Windows CI and launch. Then implement source management and metadata discovery; preserve manifest omission/removal and provenance. Audit package formats and diagnostic paths before enabling USB operations. No public schema or package repo changes yet.
