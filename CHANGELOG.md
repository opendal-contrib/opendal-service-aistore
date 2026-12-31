# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Planned for `0.1.0`; not yet published.

### Added

- Standalone `opendal-service-aistore` crate targeting `opendal-core` 0.60 and
  Rust 1.95, with native AIStore HTTP REST API v1 access for `stat`, full and
  ranged `read`, single-request `write` (including empty objects,
  `Content-Type`, and `user_metadata` through `Ais-Custom-Md`), idempotent
  `delete`, single-object `copy`, and paginated recursive or non-recursive
  `list` with literal prefix filtering.
- `Aistore` builder and serializable `AistoreConfig`, `aistore://` URI
  registration through `register_aistore_service`, endpoint and root
  validation, and configuration `Debug` output that redacts endpoint secrets
  and tokens.
- Mapping of AIStore error responses and temporary HTTP failures to OpenDAL
  error kinds.
- Live AIStore behavior tests, crate package content checks, independent
  community notices and attribution files, and supported behavior and
  limitation documentation, including rejection of `Content-Type` values
  containing `=`.
- Signed-tag release workflow with manual-first publication and automatic
  publishing disabled until crates.io Trusted Publishing is configured after
  the first manual release; `v0.1.0` is always excluded from automatic upload.

### Fixed

- Reject `.` and `..` path segments in the service path validator
  (`Operator` 0.60 normalization removes `.` segments before dispatch while
  retaining `..` segments, which the service rejects), enforce literal prefix
  matching for listings, treat AIStore's `cannot Walk non-directory` response
  as an empty listing, and avoid exposing list `atime` as OpenDAL
  `last_modified`.
