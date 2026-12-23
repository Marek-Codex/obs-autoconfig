# Changelog

All notable changes to **OBS Auto-Config Pro** are documented in this file.

## [1.0.3] — 2026-12-23

### Changed & Fixed
- **OBS Studio 33+ flattened packaging:** Switched ZIP/installer output to `obs-autoconfig\obs-autoconfig.dll` + `data\` (no `bin\64bit\`).
- **Safe upgrade cleanup:** `install.ps1` and the Inno Setup installer detect and safely remove obsolete legacy `bin\64bit\` DLL files after successful installation (with OBS closed).
- **Portable OBS documentation:** Updated `README.md` ZIP instructions for both standard (`C:\ProgramData\obs-studio\plugins\`) and portable (`<OBS root>\plugins\`) OBS installs.

## [1.0.2] — 2026-12-21

### Fixed
- **Truthful rollback reporting:** Checked the return value of `rollback_saved_backup()` and `restore_backup()` revert attempts so users are only told their profile was restored when rollback actually succeeded; otherwise the error names the backup directory path for manual recovery.
- **Parsed profile verification:** Verified `basic.ini` parses with `[Output] Mode=Advanced` and expected encoder IDs, and verified written encoder JSON files parse as valid JSON objects before reporting success.
- Cleaned up `pre_restore` snapshot initialization in `restore_backup()`.

## [1.0.1] — 2026-12-21

### Fixed
- **Transactional profile writes & automatic rollback:** Checked return codes for `config_save_safe()`, `obs_data_save_json_safe()`, `write_text_atomic()`, and `QFile::remove()`, verifying `basic.ini` exists and is non-empty before reporting success. Failed writes automatically roll back to the saved backup before reselecting the active OBS profile.
- **Restore failure safety:** `restore_backup()` now snapshots the current profile files before writing and attempts rollback on partial write errors instead of silently ignoring write failures.
- **RAII concurrency guard:** Replaced manual `g_applying.store(false)` cleanup paths with `ApplyingGuard` so early exits can never leave the apply lock stuck.
- Added unit tests for invalid profile names, missing backups, and corrupt backup JSON recovery.

## [1.0.0] — 2026-12-21

### Added
- Initial public release of **OBS Auto-Config Pro** for OBS Studio 33+ with Advanced-mode optimization, GPU/platform presets, VOD audio track configuration, backup/restore, and Plexus Forge Qt6 UI.
