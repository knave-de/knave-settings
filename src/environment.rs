//! Edits the session environment file that Villain reads on start and reload.
//!
//! The file stays the only source of these variables: Settings rewrites its
//! assignments in place and keeps comments and blank lines.

use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use toml::Value;

use crate::config::Result;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Variable {
    pub name: String,
    pub value: String,
}

pub struct Environment {
    pub path: PathBuf,
    source: String,
    baseline: Vec<Variable>,
    pub variables: Vec<Variable>,
}

impl Environment {
    /// Resolves the file the same way Villain does: `compositor.environment_file`
    /// relative to the config directory, otherwise `environment` beside it.
    pub fn load(config_file: &Path, config: &Value) -> Result<Self> {
        let base = config_file.parent().unwrap_or(Path::new("."));
        let path = match config
            .get("compositor")
            .and_then(|v| v.get("environment_file"))
            .and_then(Value::as_str)
        {
            Some(value) => resolve(value, base)?,
            None => base.join("environment"),
        };
        let source = read(&path)?;
        let variables = parse(&source).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self {
            path,
            source,
            baseline: variables.clone(),
            variables,
        })
    }

    pub fn revert(&mut self) {
        self.variables.clone_from(&self.baseline);
    }

    pub fn changed(&self) -> bool {
        self.variables != self.baseline
    }

    pub fn validate(&self) -> Result<()> {
        let mut seen = HashSet::new();
        for variable in &self.variables {
            let name = variable.name.trim();
            if !valid_name(name) {
                return Err(format!(
                    "Environment variable name {name:?} must start with a letter or _ and use only letters, digits and _."
                )
                .into());
            }
            if !seen.insert(name) {
                return Err(format!("Environment variable {name} is listed twice.").into());
            }
            if variable.value.contains(['\n', '\r', '\0']) {
                return Err(format!("{name} must be a single line.").into());
            }
        }
        Ok(())
    }

    pub fn save(&mut self) -> Result<()> {
        self.validate()?;
        if !self.changed() {
            return Ok(());
        }
        let target = match fs::canonicalize(&self.path) {
            Ok(target) => target,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !self.path.is_symlink() => {
                self.path.clone()
            }
            Err(e) => return Err(e.into()),
        };
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if read(&target)? != self.source {
            return Err(format!(
                "{} was changed elsewhere. Revert to reload it.",
                self.path.display()
            )
            .into());
        }
        let updated = render(&self.source, &self.variables);
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        if let Ok(metadata) = fs::metadata(&target) {
            temp.as_file().set_permissions(metadata.permissions())?;
        }
        temp.write_all(updated.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist(&target)?;
        fs::File::open(parent)?.sync_all()?;
        self.variables = parse(&updated)?;
        self.baseline = self.variables.clone();
        self.source = updated;
        Ok(())
    }
}

fn resolve(value: &str, base: &Path) -> Result<PathBuf> {
    if value == "~" || value.starts_with("~/") {
        let home = std::env::var_os("HOME").ok_or("HOME is not set; cannot expand ~")?;
        return Ok(PathBuf::from(home).join(value.trim_start_matches('~').trim_start_matches('/')));
    }
    Ok(base.join(value))
}

fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

fn valid_name(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && characters.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// Returns the assignment on a line, or `None` for blank lines and comments.
fn assignment(line: &str) -> Option<std::result::Result<(&str, &str), String>> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let line = line.strip_prefix("export ").unwrap_or(line);
    let Some((name, value)) = line.split_once('=') else {
        return Some(Err("expected KEY=VALUE".into()));
    };
    let name = name.trim();
    if !valid_name(name) {
        return Some(Err(format!("invalid environment variable name {name:?}")));
    }
    let value = value.trim();
    let unquoted = match (value.chars().next(), value.chars().last()) {
        (Some(q @ ('"' | '\'')), Some(end)) if end == q && value.len() >= 2 => {
            &value[1..value.len() - 1]
        }
        (Some('"' | '\''), _) | (_, Some('"' | '\'')) => {
            return Some(Err("environment value has unmatched quotes".into()));
        }
        _ => value,
    };
    Some(Ok((name, unquoted)))
}

fn parse(source: &str) -> Result<Vec<Variable>> {
    let mut variables: Vec<Variable> = Vec::new();
    for (index, line) in source.lines().enumerate() {
        let Some(parsed) = assignment(line) else {
            continue;
        };
        let (name, value) = parsed.map_err(|error| format!("line {}: {error}", index + 1))?;
        // Villain applies assignments in order, so a repeated name keeps its last value.
        variables.retain(|variable| variable.name != name);
        variables.push(Variable {
            name: name.into(),
            value: value.into(),
        });
    }
    Ok(variables)
}

fn line(variable: &Variable) -> String {
    let value = &variable.value;
    let needs_quotes =
        value.trim() != value || value.starts_with(['"', '\'']) || value.ends_with(['"', '\'']);
    // Villain strips one pair of matching outer quotes and never unescapes.
    if needs_quotes {
        format!("{}=\"{value}\"", variable.name.trim())
    } else {
        format!("{}={value}", variable.name.trim())
    }
}

fn render(source: &str, variables: &[Variable]) -> String {
    let mut written = HashSet::new();
    let mut output = String::new();
    for original in source.lines() {
        match assignment(original) {
            None | Some(Err(_)) => {
                output.push_str(original);
                output.push('\n');
            }
            Some(Ok((name, value))) => {
                let Some(variable) = variables.iter().find(|v| v.name.trim() == name) else {
                    continue;
                };
                if written.insert(name.to_owned()) {
                    if variable.value == value {
                        output.push_str(original);
                    } else {
                        output.push_str(&line(variable));
                    }
                    output.push('\n');
                }
            }
        }
    }
    for variable in variables {
        if written.insert(variable.name.trim().to_owned()) {
            output.push_str(&line(variable));
            output.push('\n');
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(name: &str, value: &str) -> Variable {
        Variable {
            name: name.into(),
            value: value.into(),
        }
    }

    #[test]
    fn parses_like_villain() -> Result<()> {
        let parsed = parse("# note\nexport A=1\nB = ' two '\nA=3\nC=\"\"\n")?;
        assert_eq!(parsed, vec![var("B", " two "), var("A", "3"), var("C", "")]);
        assert!(parse("NOT VALID=1").is_err());
        assert!(parse("A=\"open").is_err());
        assert!(parse("A").is_err());
        Ok(())
    }

    #[test]
    fn render_keeps_comments_and_round_trips_values() -> Result<()> {
        let source = "# keep\nexport A=1\n\nB=old # literal\nC=gone\n";
        let variables = vec![
            var("A", "1"),
            var("B", "new"),
            var("D", " padded "),
            var("E", "\"quoted"),
        ];
        let output = render(source, &variables);
        assert_eq!(
            output,
            "# keep\nexport A=1\n\nB=new\nD=\" padded \"\nE=\"\"quoted\"\n"
        );
        assert_eq!(parse(&output)?, variables);
        Ok(())
    }

    #[test]
    fn saves_to_configured_file_and_detects_external_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let config = dir.path().join("config.toml");
        let settings: Value = toml::from_str("[compositor]\nenvironment_file = 'env/session'\n")?;
        let mut environment = Environment::load(&config, &settings)?;
        assert_eq!(environment.path, dir.path().join("env/session"));
        assert!(environment.variables.is_empty());
        environment.variables.push(var("MOZ_ENABLE_WAYLAND", "1"));
        environment.save()?;
        assert_eq!(
            fs::read_to_string(dir.path().join("env/session"))?,
            "MOZ_ENABLE_WAYLAND=1\n"
        );

        let mut environment = Environment::load(&config, &Value::Table(Default::default()))?;
        assert_eq!(environment.path, dir.path().join("environment"));
        environment.variables.push(var("1BAD", "x"));
        assert!(environment.save().is_err());
        environment.variables[0] = var("GOOD", "x");
        fs::write(dir.path().join("environment"), "OTHER=1\n")?;
        assert!(environment.save().is_err());
        assert_eq!(
            fs::read_to_string(dir.path().join("environment"))?,
            "OTHER=1\n"
        );
        Ok(())
    }
}
