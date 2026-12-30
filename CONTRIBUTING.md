# Contributing to Tramo

Thank you for helping. A few rules keep the project easy to work on.

## Issues

* Write in English; one problem per issue; use the latest release.
* For a bug say what you did, what you expected and what happened, and attach the map's `global.cfg`
  path and the end of the log if the program stopped. A screenshot helps.
* Security problems are reported privately, see [SECURITY.md](SECURITY.md).

## Pull requests

* One change per pull request, based on the latest `main`.
* `cargo build --release` and `cargo test --release` pass (CI runs them).
* Keep large files out of the repository: link screenshots and videos in the pull request and keep
  test data small.
* Write code that reads like the code around it: its naming, its comment density, its idiom. The
  interface texts come in English and Russian (`tr("English", "Русский")`) and, with every change
  that adds or rewords one, in every other language of the interface: see [Translations](#translations).
* New code goes into new files where it can: shared files (`src/ui.rs`, `src/editor.rs`,
  `src/app.rs`, `src/main.rs`) only get small hooks.
* Commit messages say what changed for the user, in plain words.

## Building

```bash
cargo run --release
```

Linux needs `libgtk-3-dev`, `libxkbcommon-dev` and `libwayland-dev`. The logo and icons are made by
`python3 tools/make-icons.py` (Pillow, fontTools, skia-pathops).

## Translations

Write a text in English where it is used, `tr("Save")`, and run `python3 tools/i18n/i18n.py update`:
it brings every file of `locales/` up to date. **Brazilian Portuguese, English and Russian are the
standard languages: a change that brings a text brings its Portuguese and Russian too**, and CI
(`python3 tools/i18n/i18n.py check`) fails without them. Any other language is
added by its file and may lag behind. How to translate, with which programs, and what a context is: [docs/TRANSLATING.md](docs/TRANSLATING.md).
