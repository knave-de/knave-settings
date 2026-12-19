# Knave Settings

Native desktop settings for Knave, built with `knave-app` and `knave-ui`.
Settings shows inherited system values and saves edits as user overrides.

Run from this checkout on Wayland or X11:

```sh
cargo run --locked
```

Install the release executable, desktop launcher, and icon:

```sh
scripts/install.sh --user
scripts/install.sh --system
```

User installation honors `XDG_DATA_HOME` and `XDG_BIN_HOME`, defaulting to
`~/.local/share` and `~/.local/bin`. System installation defaults to
`/usr/local`, honors `PREFIX`, and requests sudo when needed. The launcher
looks for `knave-settings` on your PATH.

### Release tarball

`knave-settings-<tag>-linux-x86_64.tar.gz` ships a prebuilt `install.sh` and a
`BUILDINFO` file (`scripts/package-release.sh <tag>` builds both). Run
`./install.sh [--user | --system] [--uninstall]`; `--user` is the
default and nothing prompts except `sudo` for `--system` when needed.
`--uninstall` removes exactly the files an install of that mode writes and needs
only `install.sh` and `BUILDINFO`. Unknown flags exit with status 2.

`BUILDINFO` holds `key=value` lines in this order: `name`, `version`, `tag`,
`commit`, `knave_core` (the knave-de/knave tag or rev every `knave-*` git crate
resolves to, or `none`), `knave_ui`, `target`, `distro`, `distro_version`.
`scripts/check-release-package.sh` smoke-tests packaging, install and uninstall.

**Save & reload** writes the Knave configuration and runs `knave reload`.
Leave **Custom theme name** blank to use the built-in Knave theme.

In **Display**, choose **Import wallpaper…** to browse for a PNG or JPEG.
Settings shows a preview with the selected fit and stores the image as PNG
when saved. **Use theme default** clears the custom wallpaper.

In **Startup & dock**, choose installed apps to open at login or pin in
Overview. **Window rules** lets you choose an app or match a window by title
or app ID.

**Environment** edits the session variables Knave passes to apps, stored as
`KEY=value` lines in `environment` next to `config.toml` (or the file set by
`compositor.environment_file`). Comments in that file are kept. Restart running
apps to pick up changes.

In **Status bar**, use **General** for placement, height, autohide and clock
format. In **Layout**, choose a module’s section to move it, or use **Up** and
**Down** to reorder it. **Indicators** controls the items inside **System**.

**Keyboard** edits XKB layouts and repeat timing. **Gestures** pairs horizontal
swipes with workspace switching and vertical swipes with Overview. In **Screen
lock**, set either timeout to zero to disable that timer.

In **Windows → Behavior**, toggle server-side titlebars. GTK action buttons
follow titlebars by default. Choose **Standard** or **None** to set them independently.

Knave includes Print shortcuts for screenshots. In **Shortcuts**, add a
shortcut, enter the keys and choose **Screenshot** to add or override a binding. Pick a region, output or window and either
save to Pictures or copy to the clipboard. Choose **Reload** to bind configuration reload.
