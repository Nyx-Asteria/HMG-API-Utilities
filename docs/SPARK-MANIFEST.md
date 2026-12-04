# SPARK publisher manifest — initial v1 model

Approved direction: optional root Spark-Manifest.json; absent file generates a single catalog entry from GitHub metadata. A present invalid manifest is an error rather than silently falling back. Repository identity comes from the added URL and GitHub metadata, not manifest claims.

Example (illustrative names and layouts, not verified installer conventions):

```json
{
  "schemaVersion": 1,
  "author": "Example",
  "packages": [
    {"id":"plugin-a","name":"Plugin A","icon":"assets/a.png","tile":"assets/a-tile.png","previews":["assets/a-preview.png"]},
    {"id":"plugin-b","name":"Plugin B"}
  ],
  "distribution": [
    {"assetPattern":"a-*.zip","format":"standalone","packages":["plugin-a"]},
    {"assetPattern":"suite-*.zip","format":"bundle","packages":["plugin-a","plugin-b"],"members":[{"package":"plugin-a","path":"example/a.zip"},{"package":"plugin-b","path":"example/b.zip"}]}
  ]
}
```

Initial parser validates schema version, nonempty package list, unique case-insensitive IDs and display names. Inherits author/description from repository where omitted. Distribution records and artwork paths are stored as metadata only; not interpreted, fetched, or executed in this milestone. Exact distribution validation, versioned release manifests, relative artwork resolution and aggregate manifest formats remain open. Do not add production publisher manifests until those rules are validated.

## Current milestone
Direct public GitHub URL add, automatic root manifest discovery, source cache, enable/disable/remove/refresh, refresh all, duplicate prevention and stale-cache warnings. Catalog renders multiple entries with independent selection/details and display sizing. No releases, download operations, media access or aggregate manifest imports yet. GitHub redirects intentionally rejected; renamed repositories need current URL. API rate limit and private repositories are reported. Default branch metadata only. CI and native testing pending for this change.
