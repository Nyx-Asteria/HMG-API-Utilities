# SPARK
**Software Package Administration & Repository Kit**

[![License: FIZZY 1.0](https://img.shields.io/badge/license-FIZZY%201.0-8254b5)](https://github.com/Nyx-Asteria/FIZZY-License)

Windows desktop companion for HMG-API packages, repositories, removable media and diagnostics.

**Development preview:** foundation only; no package downloads or USB writes yet.

See [specification](docs/SPECIFICATION.md), [SPARK decisions](docs/SPARK-FOUNDATION.md) and [development handoff](docs/DEVELOPMENT-HANDOFF.md).

## Build on Windows
Install Rust stable, Visual Studio C++ Build Tools and WebView2. From the repository root:
```powershell
cargo run --manifest-path desktop/src-tauri/Cargo.toml
cargo build --release --manifest-path desktop/src-tauri/Cargo.toml
```
The release executable is desktop/src-tauri/target/release/SPARK.exe. No installer is generated.
