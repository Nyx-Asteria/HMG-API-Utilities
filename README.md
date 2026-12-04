# SPARK Custom Manifests

Community-maintained metadata and artwork for third-party HMG-API repositories. This branch does not redistribute packages. Downloads remain with original publishers.

Use [Spark-Repositories.json](Spark-Repositories.json) to import all published community manifests into SPARK (Repositories → Import manifest URL). Individual manifests and artwork are stored under `Repositories/<owner>/<repository>/`.

Tile Manager mappings follow the publisher's tagged build scripts for v1.0.0–v1.0.7; SPARK must independently inspect release bytes before installation. NEMESIS-specific archives are not mapped by this collection.

Bounce Connection mappings follow the publisher's tagged v0.1.3 build script; NEMESIS-specific archives are not mapped. Release bytes require independent SPARK inspection.

Brake Light Indicator: 27 tagged package manifests checked. Versions v0.1.0 through v0.7.6 credit `Kyle`; v0.7.7 and later credit `lemoyneiv`, used as current author in SPARK. No identity equivalence is assumed. Standalone and wrapper mappings follow published release assets and release notes, corroborated by the v0.10.4 build script. NEMESIS archives excluded; release bytes require independent SPARK inspection.

## Additional community entries

- Comfort & Startup: eight published releases. Tagged build scripts identify standalone packages and HMG-API USB wrappers; v1.2.0 and v1.2.1 universal NEMESIS USB wrappers explicitly contain an HMGAPI/updates member. NEMESIS-only assets are not mapped.
- Button Mapper and Light Studio: all six published tags each checked for the standalone ZIP and explicit HMGAPI/updates wrapper path. NEMESIS-only assets excluded.
- Projection Turn-by-Turn: development beta, no published releases; empty distribution. Version-specific conflict with wireless-carplay-aa <3.0.0-beta.1 from upstream mod.json.
- HMG-API: catalog-only until SPARK supports framework installer/update formats. No framework binary is classified as a signed mod.
- Wireless CarPlay + Android Auto: five publisher releases, exact standalone signed mod ZIP names. ADB: two publisher releases, exact standalone signed mod ZIP names. Historical copies hosted by the framework repository are not mapped to these repositories.

All mappings are based on publisher release metadata, tagged manifests and/or build scripts; actual downloaded release archive contents and signatures still require independent SPARK verification. No package binaries are redistributed. Artwork is community-created vector artwork rendered as PNG (256×256 transparent icons; 600×200 opaque tiles). No fabricated screenshots.
