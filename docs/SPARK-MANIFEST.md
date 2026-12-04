# SPARK publisher manifest — initial v1 model

Approved direction: optional root Spark-Manifest.json; absent file generates a single catalog entry from GitHub metadata. A present invalid manifest is an error rather than silently falling back. Repository identity comes from the added URL and GitHub metadata, not manifest claims.

Example (illustrative names and layouts, not verified installer conventions):

```json
{
  "schemaVersion": 1,
  "author": "Example",
  "packages": [
    {"id":"package-a","name":"Package A","icon":"assets/a.png","tile":"assets/a-tile.png","previews":["assets/a-preview.png"]},
    {"id":"package-b","name":"Package B"}
  ],
  "distribution": [
    {"assetPattern":"a-*.zip","format":"standalone","packages":["package-a"]},
    {"assetPattern":"suite-*.zip","format":"bundle","packages":["package-a","package-b"],"members":[{"package":"package-a","path":"example/a.zip"},{"package":"package-b","path":"example/b.zip"}]}
  ]
}
```

Initial parser validates schema version, nonempty package list, unique case-insensitive IDs and display names. Inherits author/description from repository where omitted. Distribution records and artwork paths are stored as metadata only; not interpreted, fetched, or executed in this milestone. Exact distribution validation, versioned release manifests, relative artwork resolution and aggregate manifest formats remain open. Do not add production publisher manifests until those rules are validated.

## Current milestone
Direct public GitHub URL add, automatic root manifest discovery, source cache, enable/disable/remove/refresh, refresh all, duplicate prevention and stale-cache warnings. Catalog renders multiple entries with independent selection/details and display sizing. No releases, download operations, media access or aggregate manifest imports yet. GitHub redirects intentionally rejected; renamed repositories need current URL. API rate limit and private repositories are reported. Default branch metadata only. CI and native testing pending for this change.

## Manifest builder and export (approved scope)
Repositories will expose individual and aggregate manifest export to a user-selected JSON file. Individual export uses the publisher manifest shape with source URL, package metadata and known distribution mappings. Aggregate export preserves source ordering, repository URLs and package metadata, with a separate versioned envelope; enabled/disabled source state may be retained for personal sharing but must not silently enable imported sources. No secrets, local paths, cache errors or USB lock state in shareable exports. Generated metadata is editable before export; unverified distribution rules must remain unspecified. Import/export round trips, multiple packages, optional metadata and ordering require tests. Builder is integrated into Repositories, not a separate sidebar page. Exact aggregate format and editable fields remain to be implemented. All application-facing terminology is package, including Package Hub. Distinguish catalog package identity from physical installable artifact and stored build.

## Publisher artwork best practices
Keep artwork in the publishing Git repository, preferably assets/icon.png, assets/tile.png and assets/preview.png (or per-package subdirectories for multi-package repositories). Use repository-relative paths in Spark-Manifest.json, e.g. "icon":"assets/icon.png", "tile":"assets/tile.png", "previews":["assets/preview.png"]. Direct HTTPS image URLs are also planned; do not use ephemeral or authenticated links. Recommended aspect ratios are 1:1 icon, 3:1 tile and 16:9 preview; these are recommendations, not required pixel dimensions. Use a short readable package name and description. Multiple preview images are supported by the metadata model.
The integrated builder will expose independent icon, tile and preview URL/path fields with live previews and generated fallbacks. Fallbacks are a stylized initial, package name, and name plus short description, respectively, adapting to each of the four themes. Use each asset independently; missing or failed custom artwork falls back, without stretching or recoloring supplied art. Cache validated images locally. Never execute SVG or active content; image retrieval requires size/type limits and safe URL validation. The current UI renders generated artwork in icon, preview and list modes and details. Custom artwork loading, caching and builder controls are not implemented in this commit.

## Import/export and builder milestone
Individual export is a schemaVersion:1 publisher manifest with explicit repository URL. Aggregate export uses {"schemaVersion":1,"kind":"spark-repositories","repositories":[<individual manifests>]}. Export preserves configured order, includes disabled sources as shareable metadata, and excludes local state, warnings and locks. Import requires explicit source URL, bounded JSON, valid package IDs and unique repositories; review then import new sources disabled, skip existing sources, no automatic downloads. Imported metadata snapshots are retained on refresh rather than silently restoring omitted entries; future upstream reconciliation remains to be designed. Direct HTTPS URL imports reject redirects; local imports use a native file chooser. Builder supports name, description, author, icon/tile/preview paths and raw JSON edits, generated fallback preview and save-as. Custom image loading is still pending; previews currently show fallbacks. Native dialogs and import/export need Windows validation. No USB operations.

## Discovery diagnostics and local corrections
Adding a source checks publisher manifest then GitHub releases. Missing artwork produces separate cosmetic warnings, not a download blocker. Published releases without assets and no releases are distinct outcomes. Release API failures are explicit. Initial discovery reads at most 30 recent releases; no package format is inferred from filenames alone. Unknown distribution and supplied-but-unvalidated mappings are distinguished; automatic package inspection and full release history remain pending. The manifest builder can apply edited metadata locally without exporting/reimporting, preserving the source enablement and updating Package Hub immediately. Refresh preserves local overrides. All source mutations redraw Package Hub; no manual synchronization required. Native verification pending.

## Repository row presentation
Repository cards default collapsed. Their header always exposes Edit and Remove; removal asks for confirmation. Clicking the repository summary expands diagnostic details and refresh/enable/export actions. Yellow warning indicates cosmetic artwork or source warnings; red stop indicates blocking discovery outcomes (unknown format, no releases/assets or release error). Pending validation is informational, not a successful format match. Expanded state is retained across redraws during the current session. Diagnostic symbols have accessible labels and tooltips. No successful-format claim until package validation exists.

## Release browsing milestone
Package details show repository-level published release history, plain-text changelog, date, asset filenames, sizes and digest availability. Stable and prerelease preferences select by publication date within the cached recent history; no fallback across channels. Per-package overrides persist locally, inherit global settings by default and are excluded from exported manifests. Commit-based selection is explicitly unresolved until ancestry support exists. Selecting older releases for inspection does not lock or download them. Release lists are still limited to 30 recent entries; package-specific filtering and mapping validation are pending. On discovery failure direct repository refresh retains prior release metadata where available and reports the error. Native validation pending.

## Latest by Commit
Initial resolver queries published releases, resolves tags through GitHub commit lookup, groups identical SHAs (stable first, then publication date for same-channel ties), and compares ancestry to retain all maximal candidates. No unpublished commits or timestamp fallback. Divergent maxima and API failures produce explicit messages. Resolution runs when opening package details with this preference or pressing Resolve; cached result is cleared on repository refresh or local metadata edits. Initial bounds: fewer than 100 fetched release records, at most 30 published candidates and 40 comparisons; exceeding a bound is an explicit unresolved outcome. Repository-level result only; package-specific eligibility and full release browser pagination remain pending. Tags outside cached browser history are not silently selected. No automatic downloads. Native and live API validation outstanding.
