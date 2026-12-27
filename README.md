# Knave Settings

![Knave Settings appearance page](docs/images/settings.png)

Native desktop settings for Knave, built with `knave-app` and `knave-ui`.
Settings shows inherited system values and saves edits as user overrides.

Run from this checkout on Wayland or X11:

```sh
cargo run --locked
```

Install Knave and its companion apps with the [desktop installation guide](https://knave-de.github.io/introduction/getting-started/), or install components manually from their release archives.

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

Choose **Review changes** to inspect or undo edits. **Apply changes** runs
`knave config check` on the new settings, writes them only
if they pass, then runs `knave reload`.
Leave **Custom theme** blank to use the built-in Knave theme.

In **Display → Arrangement**, see the connected Wayland displays and their
current positions. Set the default scale, layout, or mirroring. Choose **Add
rule** on a connected display to fill in its connector automatically. In
**Display rules**, select an advertised mode or enter a custom mode, and
configure VRR, rotation, scale, and position. Later matching rules take precedence.

In **Display → Wallpaper**, import a PNG or JPEG, choose its fit, or restore
the theme default. Settings stores imported wallpaper as PNG when saved.

In **Workspaces**, choose how extended displays switch workspaces and edit
the counts and growth policies on existing display rules. **Globally unique
IDs** also lets you reserve workspace numbers per display. Restart the Knave
session after changing the switching mode or per-display workspace policies.

In **Startup & dock**, choose installed apps to open at login or pin in
Overview. **Window rules** lets you choose an app or match a window by title
or app ID.

**Environment** edits the session variables Knave passes to apps, stored as
`KEY=value` lines in `environment` next to `config.toml` (or the file set by
`compositor.environment_file`). Comments in that file are kept. Restart running
apps to pick up changes.

In **Status bar**, use **General** for placement, height, autohide and clock
format. In **Layout**, drag modules between sections or back to **Available
modules** to remove them. You can also select a module and choose where to
place it. **Indicators** controls the items inside **System**.

In **Notifications**, choose which displays show banners. **Matching outputs**
accepts connector names or `*` and `?` patterns; select **Matching outputs** to use the
list. Set a maximum to cap how many displays show a banner at once.

**Keyboard** edits XKB layouts and repeat timing. **Gestures** pairs horizontal
swipes with workspace switching and vertical swipes with Overview. In **Screen
lock**, set either timeout to zero to disable that timer.

In **Windows → Behavior**, toggle server-side titlebars. GTK action buttons
follow titlebars by default. Choose **Standard** or **None** to set them independently.

In **Windows → Tiling layout**, preview the master position, size, and where
new windows open. **Use inherited layout** clears the user overrides when you
save. Workspace-specific position and size changes survive reloads. Bind
**Reset layout** in Shortcuts to restore the defaults on the focused workspace.

Knave includes Print shortcuts for screenshots. In **Shortcuts**, add a
shortcut, enter the keys and choose **Screenshot** to add or override a binding. Pick a region, output or window and either
save to Pictures or copy to the clipboard. Choose **Reload** to bind configuration reload, or the monitor focus/move actions to switch between displays.

In **Updates**, turn automatic update checks on or off. The release channel
comes from the install record.
