# SPARK Desktop

**Software Package Administration & Repository Kit**

[![License: FIZZY 1.0](https://img.shields.io/badge/license-FIZZY%201.0-8254b5)](https://github.com/Nyx-Asteria/FIZZY-License)

SPARK is a desktop companion for the [HMG-API](https://github.com/Open-HMG/HMG-API) modding ecosystem. Browse packages, organize your own collections, prepare and maintain removable media, and inspect diagnostic logs from one application.

> **Development status:** preparing SPARK 1.0.0 RC1. Windows portable builds have been physically tested; the installer, self-updater and Debian support are still release-candidate work. A stable 1.0 release has not been published.

## Features

| Area | What SPARK does |
| --- | --- |
| Package Hub | Browse GitHub releases and imported manifests, view artwork and changelogs, select releases and install packages to USB. |
| Collections | Group packages, retain independent version selections and install a collection together. |
| USB Library | Inspect installed archives, lock versions against deletion, review updates and manage removable media. |
| Contents | Expand nested folders, inspect files and open supported logs. |
| Logs | Browse package sessions and HMG-API diagnostic categories, view raw or severity-colored text, copy and export logs. |
| Repositories | Import repository URLs and manifests, refresh metadata, edit local manifests and manage community links. |
| Appearance | Kia, Hyundai Light, Hyundai Dark and Genesis themes. |

SPARK prepares package archives on USB; it is not a head-unit installer or firmware flashing tool. Follow the applicable HMG-API and package instructions for installation in the vehicle.

## Getting started

1. Obtain a Windows test build through [GitHub Actions](https://github.com/Nyx-Asteria/Spark-Desktop/actions/workflows/windows.yml) if you are participating in testing. Stable downloads will be listed under [Releases](https://github.com/Nyx-Asteria/Spark-Desktop/releases) when available.
2. Extract the portable executable and accompanying checksum. Verify the SHA-256 before running.
3. Launch SPARK. Open **Repositories**, then add a repository or import a manifest.
4. Browse **Package Hub**, select a release and connect a backed-up exFAT USB drive.
5. Use **USB Library** to inspect the result, manage versions and review diagnostic logs. Safely eject the drive before disconnecting it.

### Community catalog

Paste this direct manifest URL into the normal repository Add field:

```text
https://raw.githubusercontent.com/Nyx-Asteria/Spark-Desktop/Custom-Manifests/Spark-Repositories.json
```

[Browse the community manifest](https://github.com/Nyx-Asteria/Spark-Desktop/blob/Custom-Manifests/Spark-Repositories.json).

Adding a catalog imports missing repositories. Linking existing community imports is a separate operation: it associates matching existing local imports with the catalog, and changed metadata requires review. It does not restore deleted repositories.

### USB and package safety

Back up important files before testing. Review the destination, package identity and selected release before transferring. Locks protect existing archives; explicit update operations may retire verified superseded unlocked archives. SPARK checks archive integrity and destination conflicts, but a checksum alone does not establish publisher trust or vehicle compatibility. Use packages appropriate for your own vehicle and HMG-API version.

## For package authors

See the [SPARK manifest specification](docs/SPARK-MANIFEST.md) for package metadata, distribution rules and artwork. Publishers can provide their own manifests rather than relying on the community catalog.

## Building from source (Windows)

Install Rust stable, Visual Studio C++ Build Tools and WebView2. From the repository root:

```powershell
cargo run --manifest-path desktop/src-tauri/Cargo.toml
cargo test --manifest-path desktop/src-tauri/Cargo.toml
cargo build --release --manifest-path desktop/src-tauri/Cargo.toml
```

The portable release executable is generated at `desktop/src-tauri/target/release/SPARK.exe`. The current build does not generate an installer.

Frontend checks use Node.js:

```powershell
Get-ChildItem desktop/ui/*.js | ForEach-Object { node --check $_.FullName; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
Get-ChildItem desktop/tests/*.test.js | ForEach-Object { node $_.FullName; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
```

## Feedback and development

Report reproducible issues through [GitHub Issues](https://github.com/Nyx-Asteria/Spark-Desktop/issues). Include the SPARK version/build, OS, expected and actual behavior, and reproduction steps. For USB issues include the filesystem and operation involved. Remove personal information and secrets from logs before sharing.

- [RC1 roadmap](docs/RC1-ROADMAP.md)
- [Test Pass 6 acceptance matrix](docs/TEST-PASS-6.md)
- [Development specification](docs/SPECIFICATION.md)

## Credits and license

SPARK is developed by Nyx Asteria. HMG-API is developed by Open-HMG and its contributors. Third-party packages remain the work of their respective authors and are subject to their own licenses. SPARK is an independent companion application, not an official Hyundai, Kia or Genesis product.

SPARK is licensed under [FIZZY License 1.0](https://github.com/Nyx-Asteria/FIZZY-License).
