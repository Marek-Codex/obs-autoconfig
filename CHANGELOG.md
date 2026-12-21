# Changelog

All notable changes to **OBS Auto-Config Pro** are documented in this file.

## [1.0.1] — 2026-12-21

### Fixed
- **Transactional profile writes & automatic rollback:** Checked return codes for `config_save_safe()`, `obs_data_save_json_safe()`, `write_text_atomic()`, and `QFile::remove()`, verifying `basic.ini` exists and is non-empty before reporting success. Failed writes automatically roll back to the saved backup before reselecting the active OBS profile.
- **Restore failure safety:** `restore_backup()` now snapshots the current profile files before writing and attempts rollback on partial write errors instead of silently ignoring write failures.
- **RAII concurrency guard:** Replaced manual `g_applying.store(false)` cleanup paths with `ApplyingGuard` so early exits can never leave the apply lock stuck.
- Added unit tests for invalid profile names, missing backups, and corrupt backup JSON recovery.

## [1.0.0] — 2026-12-21

### Added
- Initial public release of **OBS Auto-Config Pro** for OBS Studio 33+ with Advanced-mode optimization, GPU/platform presets, VOD audio track configuration, backup/restore, and Plexus Forge Qt6 UI.
