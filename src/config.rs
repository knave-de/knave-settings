use std::{
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};

use knave_config::{Config, ConfigDocument, LayoutConfig};
use toml::{Table, Value};
use toml_edit::{DocumentMut, Item};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const LAYOUT_KEYS: [&str; 3] = ["master_percent", "master_position", "new_window"];

pub struct Snapshot {
    pub values: Value,
    pub layout_defaults: LayoutDefaults,
}

#[derive(Default)]
pub struct LayoutDefaults {
    pub values: LayoutConfig,
    pub reset_error: Option<String>,
}

pub fn load(path: &Path) -> Result<Snapshot> {
    snapshot(&ConfigDocument::load_session_path(path)?)
}

fn snapshot(document: &ConfigDocument) -> Result<Snapshot> {
    let mut user: Value = toml::from_str(&document.source())?;
    let values = draft_from_document(document, &user)?;
    let mut defaults = LayoutDefaults {
        values: document.config().compositor.layout,
        reset_error: None,
    };
    if let Some(layout) = user
        .get_mut("compositor")
        .and_then(|compositor| compositor.get_mut("layout"))
        .and_then(Value::as_table_mut)
    {
        let original_len = layout.len();
        layout.retain(|key, _| !LAYOUT_KEYS.contains(&key));
        if layout.len() != original_len {
            match document.with_user_source(&toml::to_string(&user)?) {
                Ok(inherited) => defaults.values = inherited.config().compositor.layout,
                Err(error) => defaults.reset_error = Some(error.to_string()),
            }
        }
    }
    Ok(Snapshot {
        values,
        layout_defaults: defaults,
    })
}

fn draft_from_document(document: &ConfigDocument, user: &Value) -> Result<Value> {
    let mut draft = draft_from_source(document.config().clone(), &document.effective_source())?;
    let user_layout = user.get("compositor").and_then(|value| value.get("layout"));
    let draft_layout = draft["compositor"]["layout"]
        .as_table_mut()
        .expect("serialized layout table");
    // Store just the user overrides for layout, so removing an override is a
    // detectable edit even when its value matches the inherited default.
    for key in LAYOUT_KEYS {
        if user_layout.and_then(|layout| layout.get(key)).is_none() {
            draft_layout.remove(key);
        }
    }
    Ok(draft)
}

fn draft_from_source(typed: Config, source: &str) -> Result<Value> {
    let source: Value = toml::from_str(source)?;
    let mut result = Value::try_from(typed)?;
    if source
        .get("appearance")
        .and_then(|v| v.get("theme"))
        .and_then(|v| v.get("theme"))
        .is_none()
    {
        result["appearance"]["theme"]
            .as_table_mut()
            .expect("serialized theme table")
            .remove("theme");
    }
    retain_source_fields(&mut result, &source);
    Ok(result)
}

// Keep future settings in list entries even when an entry is edited or moved.
fn retain_source_fields(typed: &mut Value, source: &Value) {
    match (typed, source) {
        (Value::Table(typed), Value::Table(source)) => {
            for (key, value) in source {
                if let Some(typed_value) = typed.get_mut(key) {
                    retain_source_fields(typed_value, value);
                } else {
                    typed.insert(key.clone(), value.clone());
                }
            }
        }
        (Value::Array(typed), Value::Array(source)) => {
            for (typed, source) in typed.iter_mut().zip(source) {
                retain_source_fields(typed, source);
            }
        }
        _ => {}
    }
}

fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

pub fn valid_capture(mode: Option<&str>, destination: Option<&str>) -> bool {
    matches!(mode, Some("region" | "output" | "window"))
        && matches!(destination, Some("save" | "clipboard"))
}

/// Knave looks keys up by XKB name, so rewrite typed symbols such as `\\`.
fn normalize_keys(keys: &str) -> String {
    let trimmed = keys.trim();
    // `+` separates keys, so it is only a key itself at the end: `MOD++`.
    let (keys, plus) = match trimmed.strip_suffix('+').map(str::trim_end) {
        Some("") => return "plus".into(),
        Some(rest) if rest.ends_with('+') => (rest, true),
        _ => (keys, false),
    };
    let mut normalized = keys
        .split('+')
        .map(|token| symbol_name(token.trim()).unwrap_or(token))
        .collect::<Vec<_>>()
        .join("+");
    if plus {
        normalized.push_str("plus");
    }
    normalized
}

fn symbol_name(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "!" => "exclam",
        "\"" => "quotedbl",
        "#" => "numbersign",
        "$" => "dollar",
        "%" => "percent",
        "&" => "ampersand",
        "'" => "apostrophe",
        "(" => "parenleft",
        ")" => "parenright",
        "*" => "asterisk",
        "," => "comma",
        "-" => "minus",
        "." => "period",
        "/" => "slash",
        ":" => "colon",
        ";" => "semicolon",
        "<" => "less",
        "=" => "equal",
        ">" => "greater",
        "?" => "question",
        "@" => "at",
        "[" => "bracketleft",
        "\\" => "backslash",
        "]" => "bracketright",
        "^" => "asciicircum",
        "_" => "underscore",
        "`" => "grave",
        "{" => "braceleft",
        "|" => "bar",
        "}" => "braceright",
        _ => return None,
    })
}

/// Ask the installed Knave whether it can start and reload with a file.
pub fn knave_check(path: &Path) -> Result<()> {
    check_with("knave", path)
}

fn check_with(program: impl AsRef<OsStr>, path: &Path) -> Result<()> {
    let output = Command::new(program)
        .args(["config", "check"])
        .env("KNAVE_CONFIG", path)
        .output()
        .map_err(|error| format!("Not saved. Could not run knave config check: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    let error = error.trim();
    let detail = error.strip_prefix("knave: ").unwrap_or(error);
    Err(if detail.is_empty() {
        format!("Not saved. knave config check failed: {}", output.status)
    } else {
        format!("Not saved. {detail}")
    }
    .into())
}

/// Writes the draft only if `check` accepts a file holding the merged result.
pub fn save(
    path: &Path,
    baseline: &Value,
    draft: &Value,
    check: impl FnOnce(&Path) -> Result<()>,
) -> Result<Snapshot> {
    let mut draft = draft.clone();
    if let Some(bindings) = draft
        .get_mut("compositor")
        .and_then(|compositor| compositor.get_mut("bind"))
        .and_then(Value::as_array_mut)
    {
        for binding in bindings {
            if let Some(Value::String(keys)) = binding.get_mut("keys") {
                *keys = normalize_keys(keys);
            }
        }
    }
    let draft = &draft;
    // Match knave-config's private writer lock across atomic file replacements.
    let user_path = path;
    let target = match fs::canonicalize(path) {
        Ok(target) => target,
        Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => path.to_owned(),
        Err(e) => return Err(e.into()),
    };
    let path = target.as_path();
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let directory = fs::File::open(parent)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
    loop {
        match directory.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err("Another app is saving settings. Try again.".into());
            }
            Err(fs::TryLockError::Error(error)) => return Err(error.into()),
        }
    }
    let source = read(path)?;
    let mut document: DocumentMut = source.parse()?;
    let current = ConfigDocument::load_session_path(user_path)?;
    let latest = draft_from_document(&current, &toml::from_str(&current.source())?)?;
    let mut keys = Vec::new();
    patch(document.as_table_mut(), &mut keys, baseline, draft, &latest)?;
    let updated = document.to_string();
    let candidate = current.with_user_source(&updated)?;
    let typed = candidate.config();
    if baseline.get("compositor").and_then(|v| v.get("bind"))
        != draft.get("compositor").and_then(|v| v.get("bind"))
    {
        for binding in &typed.compositor.bind {
            if binding.dispatch == "screenshot"
                && !matches!(binding.args.as_slice(),[mode,dest] if valid_capture(Some(mode),Some(dest)))
            {
                return Err("Screenshot needs a capture mode (region, output or window) and a destination (save or clipboard).".into());
            }
            if matches!(binding.dispatch.as_str(), "workspace" | "move-to-workspace")
                && !matches!(binding.args.as_slice(), [number] if number.parse::<usize>().is_ok_and(|number| number > 0))
            {
                return Err(format!(
                    "Shortcut {} needs one argument: a workspace number of 1 or more.",
                    binding.keys
                )
                .into());
            }
            if binding.keys.trim().is_empty()
                || binding.dispatch.trim().is_empty()
                || (binding.dispatch == "exec"
                    && binding.args.first().is_none_or(|arg| arg.trim().is_empty()))
            {
                return Err(
                    "Every shortcut needs keys and an action, and exec needs a program.".into(),
                );
            }
        }
    }
    let saved = snapshot(&candidate)?;
    // Knave resolves the environment file relative to the configuration, so the
    // checked copy sits beside it. KNAVE_CONFIG disables system layers, so the
    // copy holds the already merged settings.
    let beside = user_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut proposed = tempfile::Builder::new()
        .prefix(".knave-settings-check-")
        .suffix(".toml")
        .tempfile_in(beside)?;
    proposed.write_all(candidate.effective_source().as_bytes())?;
    check(proposed.path())?;
    drop(proposed);
    if updated != source {
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        if let Ok(metadata) = fs::metadata(path) {
            temp.as_file().set_permissions(metadata.permissions())?;
        }
        temp.write_all(updated.as_bytes())?;
        temp.as_file().sync_all()?;
        if read(path)? != source {
            return Err("The configuration changed while saving. Try again.".into());
        }
        temp.persist(path)?;
        directory.sync_all()?;
    }
    Ok(saved)
}

fn patch(
    document: &mut toml_edit::Table,
    path: &mut Vec<String>,
    baseline: &Value,
    draft: &Value,
    latest: &Value,
) -> Result<()> {
    let empty = Table::new();
    let before = baseline.as_table().unwrap_or(&empty);
    let after = draft.as_table().unwrap_or(&empty);
    for key in before
        .keys()
        .chain(after.keys().filter(|key| !before.contains_key(*key)))
    {
        let old = before.get(key);
        let new = after.get(key);
        if old == new {
            continue;
        }
        let live = latest.get(key);
        path.push(key.clone());
        if let Some(new @ Value::Table(_)) = new {
            if let Some(inline) = document.get(key).and_then(Item::as_inline_table).cloned() {
                document[key] = Item::Table(inline.into_table());
            }
            if !document.contains_key(key) {
                let mut table = toml_edit::Table::new();
                table.set_implicit(true);
                document.insert(key, Item::Table(table));
            }
            let table = document[key]
                .as_table_mut()
                .ok_or("Expected a settings table")?;
            let empty = Value::Table(Table::new());
            patch(
                table,
                path,
                old.unwrap_or(&empty),
                new,
                live.unwrap_or(&empty),
            )?;
        } else {
            if live != old && live != new {
                return Err(format!(
                    "{} was changed elsewhere. Revert to reload the file.",
                    path.join(".")
                )
                .into());
            }
            if let Some(value) = new {
                let serialized =
                    toml_edit::ser::to_document(&Table::from_iter([(key.clone(), value.clone())]))?;
                let mut replacement = serialized[key].clone();
                if let (Some(old), Some(new), Some(existing)) = (
                    old.and_then(Value::as_array),
                    value.as_array(),
                    document.get(key).and_then(Item::as_array_of_tables),
                ) {
                    replacement = Item::ArrayOfTables(patch_array(existing, old, new, path)?);
                }
                if let (Some(old), Some(new)) = (
                    document.get(key).and_then(Item::as_value),
                    replacement.as_value_mut(),
                ) {
                    *new.decor_mut() = old.decor().clone();
                }
                document.insert(key, replacement);
            } else {
                document.remove(key);
            }
        }
        path.pop();
    }
    Ok(())
}

fn patch_array(
    existing: &toml_edit::ArrayOfTables,
    old: &[Value],
    new: &[Value],
    path: &mut Vec<String>,
) -> Result<toml_edit::ArrayOfTables> {
    let mut used = vec![false; old.len()];
    let mut matches = Vec::with_capacity(new.len());
    for entry in new {
        let matching = old
            .iter()
            .enumerate()
            .position(|(index, previous)| !used[index] && previous == entry);
        if let Some(index) = matching {
            used[index] = true;
        }
        matches.push(matching);
    }
    let mut result = toml_edit::ArrayOfTables::new();
    let position = existing.get(0).and_then(toml_edit::Table::position);
    for (index, (entry, matching)) in new.iter().zip(matches).enumerate() {
        let matching =
            matching.or_else(|| (old.len() == new.len() && !used[index]).then_some(index));
        let mut table = if let Some((previous, mut table)) =
            matching.and_then(|index| Some((&old[index], existing.get(index)?.clone())))
        {
            patch(&mut table, path, previous, entry, previous)?;
            table
        } else {
            toml_edit::ser::to_document(entry)?.into_table()
        };
        if let Some(position) = position {
            position_tables(&mut table, position);
        }
        result.push(table);
    }
    Ok(result)
}

fn position_tables(table: &mut toml_edit::Table, position: isize) {
    table.set_position(position);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(table) => position_tables(table, position),
            Item::ArrayOfTables(tables) => {
                for table in tables.iter_mut() {
                    position_tables(table, position);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::{path, set};

    fn load(path: &Path) -> Result<Value> {
        Ok(super::load(path)?.values)
    }

    fn save(
        path: &Path,
        baseline: &Value,
        draft: &Value,
        check: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<Value> {
        Ok(super::save(path, baseline, draft, check)?.values)
    }

    fn accept(_: &Path) -> Result<()> {
        Ok(())
    }

    #[test]
    fn settings_knave_rejects_are_not_written() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        let original = "[compositor]\nidle_lock_seconds = 60\n";
        fs::write(&file, original)?;
        let base = load(&file)?;
        let mut draft = base.clone();
        draft["compositor"]["idle_lock_seconds"] = 90.into();

        // Stands in for knave: rejects the proposed value, read from the copy.
        let knave = tempfile::tempdir()?;
        let program = knave.path().join("knave");
        fs::write(
            &program,
            "#!/bin/sh\n[ \"$1 $2\" = 'config check' ] || exit 2\nif grep -q 'idle_lock_seconds = 90' \"$KNAVE_CONFIG\"; then echo 'knave: rejected' >&2; exit 1; fi\n",
        )?;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))?;
        let check = |path: &Path| {
            assert_eq!(path.parent(), file.parent());
            check_with(&program, path)
        };
        let error = save(&file, &base, &draft, check).unwrap_err();
        assert_eq!(error.to_string(), "Not saved. rejected");
        assert_eq!(fs::read_to_string(&file)?, original);

        // Without a working knave nothing can be verified, so nothing is saved.
        let missing = knave.path().join("missing");
        assert!(save(&file, &base, &draft, |path| check_with(&missing, path)).is_err());
        assert_eq!(fs::read_to_string(&file)?, original);

        draft["compositor"]["idle_lock_seconds"] = 120.into();
        save(&file, &base, &draft, check)?;
        assert_eq!(load(&file)?, draft);
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn blank_custom_theme_uses_knaves_builtin_theme() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("config.toml");
        fs::write(
            &file,
            "[appearance.theme]\ntheme = 'custom'\nmode = 'light'\n",
        )?;
        let baseline = load(&file)?;
        let mut draft = baseline.clone();
        set(&mut draft, &path("appearance.theme.theme"), None);
        let saved = save(&file, &baseline, &draft, accept)?;
        assert!(crate::forms::get(&saved, &path("appearance.theme.theme")).is_none());
        let typed: Config = saved.try_into()?;
        assert_eq!(typed.appearance.theme_name, "knave");
        assert_eq!(typed.appearance.theme, knave_config::Theme::Light);
        Ok(())
    }

    #[test]
    fn save_merges_external_edits_and_preserves_unknown_rule_fields() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("config.toml");
        let source = "# retained\n[[compositor.device]]\nname = 'Mouse'\nfuture = true\n";
        fs::write(&file, source)?;
        let baseline = load(&file)?;
        let mut draft = baseline.clone();
        let mut rule = path("compositor.device");
        rule.push(crate::forms::Part::Index(0));
        rule.extend(path("left_handed"));
        set(&mut draft, &rule, Some(Value::Boolean(true)));
        fs::write(
            &file,
            format!("{source}\n[portal]\nreduced_motion = true # external\n"),
        )?;
        save(&file, &baseline, &draft, accept)?;
        let saved = fs::read_to_string(&file)?;
        assert!(saved.contains("# retained"));
        assert!(saved.contains("reduced_motion = true # external"));
        assert!(saved.contains("future = true"));
        assert!(saved.contains("left_handed = true"));
        Ok(())
    }

    #[test]
    fn rejects_conflicting_changes_and_removes_explicit_overrides() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("config.toml");
        let original = "[shell.wallpaper]\nimage = '/original.png'\n\n[notifications.app.\"org.example.App\"]\nenabled = false\n";
        fs::write(&file, original)?;
        let baseline = load(&file)?;
        let mut draft = baseline.clone();
        set(&mut draft, &path("shell.wallpaper.image"), None);
        let mut policy = path("notifications.app");
        policy.push(crate::forms::Part::Key("org.example.App".into()));
        set(&mut draft, &policy, None);

        let external = original.replace("/original.png", "/external.png");
        fs::write(&file, &external)?;
        assert!(save(&file, &baseline, &draft, accept).is_err());
        assert_eq!(fs::read_to_string(&file)?, external);

        fs::write(&file, original)?;
        let saved = save(&file, &baseline, &draft, accept)?;
        let typed: Config = saved.try_into()?;
        assert!(typed.shell.wallpaper.image.is_none());
        assert!(typed.notifications.app.is_empty());
        Ok(())
    }

    #[test]
    fn invalid_screenshot_is_not_written() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        let base = load(&file)?;
        for args in [
            "[]",
            "['region']",
            "['area','save']",
            "['window','file']",
            "['output','save','extra']",
        ] {
            let mut draft = base.clone();
            let entry: Value =
                toml::from_str(&format!("keys='F9'\ndispatch='screenshot'\nargs={args}"))?;
            draft["compositor"]["bind"] = Value::Array(vec![entry]);
            assert!(save(&file, &base, &draft, accept).is_err());
            assert!(!file.exists());
        }
        Ok(())
    }

    #[test]
    fn shortcut_symbols_are_saved_as_key_names() -> Result<()> {
        for (typed, saved) in [
            ("mod+shift+\\", "mod+shift+backslash"),
            ("MOD + /", "MOD +slash"),
            ("MOD++", "MOD+plus"),
            ("+", "plus"),
            ("MOD", "MOD"),
            ("MOD+", "MOD+"),
            ("MOD+Q", "MOD+Q"),
        ] {
            assert_eq!(normalize_keys(typed), saved);
        }
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        // An already saved symbol is repaired by the next save.
        fs::write(
            &file,
            "[[compositor.bind]]\nkeys = 'mod+shift+\\'\ndispatch = 'workspace'\nargs = ['2']\n",
        )?;
        let base = load(&file)?;
        let saved = save(&file, &base, &base, accept)?;
        assert_eq!(
            saved["compositor"]["bind"][0]["keys"].as_str(),
            Some("mod+shift+backslash")
        );
        assert_eq!(load(&file)?, saved);
        Ok(())
    }

    #[test]
    fn invalid_workspace_shortcut_is_not_written() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        let base = load(&file)?;
        for dispatch in ["workspace", "move-to-workspace"] {
            for args in ["[]", "['']", "['0']", "['x']", "['1','2']"] {
                let mut draft = base.clone();
                let entry: Value =
                    toml::from_str(&format!("keys='F9'\ndispatch='{dispatch}'\nargs={args}"))?;
                draft["compositor"]["bind"] = Value::Array(vec![entry]);
                assert!(save(&file, &base, &draft, accept).is_err());
                assert!(!file.exists());
            }
        }
        Ok(())
    }

    #[test]
    fn current_desktop_settings_round_trip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("settings");
        fs::write(
            &target,
            "# keep me\n[[compositor.gesture.bind]]\nfingers=3\ndirection='horizontal'\naction='workspace'\n",
        )?;
        let file = dir.path().join("config.toml");
        std::os::unix::fs::symlink(&target, &file)?;
        let base = load(&file)?;
        let mut draft = base.clone();
        draft["compositor"]["titlebar"]["enabled"] = false.into();
        draft["session"]["window_controls"] = "standard".into();
        draft["shell"]["bar"]["position"] = "bottom".into();
        draft["compositor"]["keyboard"]["layout"] = "us,de".into();
        draft["compositor"]["idle_lock_seconds"] = 0.into();
        draft["compositor"]["locked_power_off_seconds"] = 90.into();
        draft["compositor"]["input"]["allow_virtual_pointer"] = false.into();
        let mut direction = path("compositor.gesture.bind");
        direction.extend([
            crate::forms::Part::Index(0),
            crate::forms::Part::Key("direction".into()),
        ]);
        crate::forms::select(&mut draft, &direction, Some("vertical".into()));
        assert_eq!(
            draft["compositor"]["gesture"]["bind"][0]["action"].as_str(),
            Some("overview")
        );
        save(&file, &base, &draft, accept)?;
        assert!(file.is_symlink());
        assert!(fs::read_to_string(target)?.contains("# keep me"));
        assert_eq!(load(&file)?, draft);
        let mut invalid = draft.clone();
        invalid["shell"]["bar"]["height"] = 65.into();
        assert!(save(&file, &draft, &invalid, accept).is_err());
        assert_eq!(load(&file)?, draft);
        Ok(())
    }

    #[test]
    fn workspace_mode_and_output_display_round_trip_and_validate() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        let original = r#"# keep comment
[compositor.workspace]
mode = "globally_unique"
predefined = 2

[compositor.output]
layout = "horizontal"
future = true

[[compositor.output.display]]
name = "DP-1"
mode = "2560x1440@144"
vrr = "fullscreen"
transform = "90"
scale = 1.5
position = [1920, 0]
workspaces = { count = 3, dynamic = false, ids = [2, 4, 6] }
"#;
        fs::write(&file, original)?;
        let base = load(&file)?;
        let mut draft = base.clone();
        draft["compositor"]["output"]["layout"] = "vertical".into();
        draft["compositor"]["output"]["mirror"] = false.into();
        draft["compositor"]["output"]["display"][0]["position"] =
            Value::Array(vec![0.into(), (-1080).into()]);
        draft["compositor"]["output"]["display"][0]["workspaces"]["ids"] =
            Value::Array(vec![2.into(), 5.into(), 8.into()]);
        let saved = save(&file, &base, &draft, accept)?;
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("# keep comment"));
        assert!(text.contains("future = true"));
        let typed: Config = saved.clone().try_into()?;
        assert_eq!(
            typed.compositor.workspace.mode,
            knave_config::WorkspaceMode::GloballyUnique
        );
        assert_eq!(
            typed.compositor.output.layout,
            knave_config::OutputLayout::Vertical
        );
        let display = &typed.compositor.output.display[0];
        assert_eq!(display.position, Some([0, -1080]));
        assert_eq!(display.workspaces.as_ref().unwrap().ids, vec![2, 5, 8]);

        // Switching to independent while explicit IDs remain must be rejected without writing.
        let mut invalid_mode = saved.clone();
        invalid_mode["compositor"]["workspace"]["mode"] = "independent".into();
        assert!(save(&file, &saved, &invalid_mode, accept).is_err());

        // Invalid display fields must be rejected without writing.
        for mutate in [
            |d: &mut Value| d["compositor"]["output"]["display"][0]["name"] = "".into(),
            |d: &mut Value| d["compositor"]["output"]["display"][0]["mode"] = "bad".into(),
            |d: &mut Value| d["compositor"]["output"]["display"][0]["scale"] = 5.0.into(),
            |d: &mut Value| {
                d["compositor"]["output"]["display"][0]["position"] =
                    Value::Array(vec![200_000.into(), 0.into()])
            },
            |d: &mut Value| {
                d["compositor"]["output"]["display"][0]["workspaces"]["ids"] =
                    Value::Array(vec![2.into(), 2.into()])
            },
        ] {
            let mut bad = saved.clone();
            mutate(&mut bad);
            assert!(save(&file, &saved, &bad, accept).is_err());
        }
        assert_eq!(fs::read_to_string(&file)?, text);

        // Removing workspaces and switching to independent succeeds cleanly.
        let mut independent = saved.clone();
        independent["compositor"]["workspace"]["mode"] = "independent".into();
        set(
            &mut independent,
            &path("compositor.output.display")
                .into_iter()
                .chain([
                    crate::forms::Part::Index(0),
                    crate::forms::Part::Key("workspaces".into()),
                ])
                .collect::<Vec<_>>(),
            None,
        );
        let saved = save(&file, &saved, &independent, accept)?;
        let typed: Config = saved.try_into()?;
        assert_eq!(
            typed.compositor.workspace.mode,
            knave_config::WorkspaceMode::Independent
        );
        assert!(typed.compositor.output.display[0].workspaces.is_none());
        Ok(())
    }

    #[test]
    fn updates_check_round_trips_and_preserves_unknown_keys() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("config.toml");
        fs::write(&file, "[updates]\nfuture = 1 # keep\n")?;
        let base = load(&file)?;
        assert_eq!(base["updates"]["check"].as_bool(), Some(true));
        let mut draft = base.clone();
        draft["updates"]["check"] = false.into();
        let saved = save(&file, &base, &draft, accept)?;
        let text = fs::read_to_string(&file)?;
        assert!(text.contains("future = 1 # keep"));
        let typed: Config = saved.try_into()?;
        assert!(!typed.updates.check);
        Ok(())
    }
}
