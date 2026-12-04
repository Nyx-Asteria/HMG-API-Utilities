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
