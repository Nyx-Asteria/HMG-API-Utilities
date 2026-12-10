# SPARK — Test pass 5 (Windows portable)

This is an unreleased development build, not a public 1.0 release. Download the artifact from the Windows portable test build workflow for the commit associated with this guide. Extract the ZIP and launch SPARK.exe normally. No special environment variables or administrator shell are required for normal installation.

## Before testing

- Back up existing SPARK settings/repository data and the USB contents. Use a spare mounted exFAT USB for destructive and interruption tests, not your only firmware/mod recovery media.
- Keep a copy of the previous build. Do not remove SPARK transaction markers or recovery files during a failed operation.
- Do not test by disconnecting a drive that Windows is actively writing to. Use the app's Pause control first; then close/reopen or safely eject after writes stop.
- Record the build commit, drive identity, actual result and any error messages. Do not publish logs containing tokens or personal information.

## Test sequence

| Test | Expected result |
|---|---|
| 1. Launch normally | Window opens at 1280×750; existing sources, settings and collections are preserved. No launch command. |
| 2. Repositories | Refresh progress advances; warnings are visible; optional community migration previews differences before applying. |
| 3. Hub and package details | Icons/List, correct publisher art or fallback, full-width banner, ordered populated screenshot slots, changelog and latest published release. |
| 4. USB discovery | Insert/select an exFAT drive; capacity and packages appear, including known packages installed outside SPARK. Switch drives and confirm selection/folder/log state resets. |
| 5. USB navigation | Open USB from Hub, Collections or package details; Back restores original view and scroll. |
| 6. Single install | Select one available package, review, cancel once (no USB changes), then confirm. Exact ZIP and inventory appear after verified completion. |
| 7. Multi-install | Select several known-compatible packages, one consolidated review, then confirm; verify all expected ZIPs, selection cleared and no stale footer. Include the framework only if appropriate for the test media. |
| 8. Collections | Create two collections, add the same package to both, pin a version in one, leave Latest Release in the other; restart and verify independent persistence. Disable a required source and ensure installation is blocked without losing membership. Re-enable and install a compatible collection. |
| 9. USB lock/delete | Lock a test package, verify distinct lock color and disabled trash. Unlock it, check center-out red hover animation, then confirm deletion of a disposable package. Test multi-delete of unlocked packages; locked and unrelated files remain. |
| 10. USB update | Use an unlocked older package with a known newer published build. Confirm retirement review, verify new ZIP before old removal. Preserve locked/unknown builds and unrelated files. Do not assume coexisting versions are safe on the head unit. |
| 11. Logs/Contents | Open actual legacy exported logs, severity/raw/copy/export, ZIP exports, folder breadcrumbs, internal-file toggle. Synthetic session names can test Short/Long grouping. |
| 12. Pause/recovery | On disposable media, pause a multi-package transfer while progress is active, close/reopen, review and resume. Verify exact expected files and inventory; completed recovery should not require another write. |
| 13. Themes | Kia, Hyundai Light, Hyundai Dark and Genesis; note clipping, contrast, artwork and animation issues. |

Optional developer-only transfer-delay instrumentation is available if the transfer is too fast to pause; it is not needed to enable installation. In PowerShell, from the extracted test-build directory:

```powershell
$env:SPARK_TEST_TRANSFER_DELAY_MS = "1500"
.\SPARK.exe
Remove-Item Env:SPARK_TEST_TRANSFER_DELAY_MS
```

## Report

For each failure, record the test number, expected vs actual behavior, exact message and screenshot if useful. Preserve the USB transaction state if recovery is required. The automated suite does not replace real removable-media tests or visual review.

The SHA-256 sidecar is a build integrity checksum, not a publisher signature.
