# Versions and releases

As openOMSI does it. A version is `MAJOR.MINOR.PATCH`, the `version` in `Cargo.toml`: `PATCH` goes up by
one with each release, `MINOR` when something large changes.

| Channel | What it is | Who gets it |
| --- | --- | --- |
| **Stable** (default) | A beta that was tested and promoted | Everyone: the updater and `releases/latest` see only these |
| **Beta** | A build of `main`, published as a GitHub pre-release | Testers, who choose **Beta** in Tramo's **Updates** window |

## Publish a beta

1. Raise `version` in `Cargo.toml` (`cargo check` brings `Cargo.lock` along) and write its section in
   `CHANGELOG.md`: `## <version> - <date>`. Push to `main`.
2. **Actions > Release > Run workflow** from `main`. It runs the tests, builds Windows and
   Linux (x64 and ARM64) and Android, and publishes the pre-release `v<version>` with those notes
   and `SHA256SUMS`. macOS is built only with **Build the macOS packages too** ticked.
3. A platform whose runner never came is missing from the beta: **Re-run failed jobs** on that run
   adds its files.

## Promote it to stable

**Actions > Promote a beta > Run workflow**, with the version. Same tag, same files; nothing is built
again. A beta that lacks a platform (macOS aside), or is not newer than the stable release, is refused.

A published version never changes: a mistake is fixed with a new version.
