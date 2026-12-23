# The macOS x64 binary is built on an Intel runner

## Context

Both macOS binaries were built on `macos-latest`, which is arm64. On 23 December 2026 GitHub had too
few of those runners: a job that gets none within 15 minutes is dropped, and a release needs every
build. The x64 build was dropped three times in a row, so 0.9.2 could not be released.

## Decision

**CI builds `yate-macos-x64` on `macos-15-intel` and `yate-macos-arm64` on `macos-latest`**, as imp
and imp-aly do.

## Consequences

- A release needs one arm64 macOS runner in place of two.
- The x64 binary runs its `--version` check on an Intel processor, not in Rosetta.
- When GitHub drops its Intel runners, the build moves back to `macos-latest`, which can compile for
  x64.
