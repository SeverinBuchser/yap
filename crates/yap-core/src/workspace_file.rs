//! A Workspace file (#10): yap's own `.yap-workspace`, or a `.code-workspace` from Cursor or VS Code.
//! It lists the Workspace's Folders and holds its environment, its ignore patterns, and the
//! Settings it overrides.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

use crate::settings::{self, Layer};
use crate::workspace::Folder;
use crate::{dotenv, jsonc};

/// The extension of yap's own Workspace files.
const YAP: &str = "yap-workspace";
/// The extension of Cursor's and VS Code's.
const CODE: &str = "code-workspace";
/// Where a `.code-workspace` holds settings, and what yap's start with there.
const CODE_SETTINGS: &str = "settings";
const CODE_PREFIX: &str = "yap.";

/// Variables yap sets for its own use, which a Workspace can't override.
const OWN_VARIABLES: &[&str] =
    &["YAP_TERMINAL", "YAP_PROMPT_FILE", "YAP_ENV_FILE", "YAP_ZDOTDIR", "YAP_BASH_LOGIN", "YAP_XDG_DATA_DIRS"];

/// Why a Workspace file can't be opened or saved.
#[derive(Debug, thiserror::Error)]
pub enum WorkspaceFileError {
    /// It can't be read, or isn't what a Workspace file should be.
    #[error("can't open {}: {message}", path.display())]
    Open { path: PathBuf, message: String },
    /// The name doesn't say which kind of Workspace file it is.
    #[error("can't save {}: a Workspace file's name ends in .{YAP} or .{CODE}", .0.display())]
    Extension(PathBuf),
    /// The window only shows files (#24).
    #[error("this window has no Workspace to save: open one with `yap <folder>`")]
    NoWorkspace,
    /// The Workspace has no file to add a Folder to: save it as one first.
    #[error("this Workspace has no Workspace file to add a Folder to: save it as one first")]
    NoFile,
    /// There's a file already.
    #[error("{} exists already: overwrite it with --force", .0.display())]
    Exists(PathBuf),
    /// It can't be written.
    #[error("can't save {}: {message}", path.display())]
    Save { path: PathBuf, message: String },
}

/// Whether `path` is named like a Workspace file.
pub fn is_workspace_file(path: &Path) -> bool {
    format_of(path).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Yap,
    Code,
}

fn format_of(path: &Path) -> Option<Format> {
    match path.extension()?.to_str()? {
        YAP => Some(Format::Yap),
        CODE => Some(Format::Code),
        _ => None,
    }
}

/// Lets `edit` change yap's Settings in the JSON `object` of the Workspace file at `path`: it gets
/// the map they're in and what each key starts with there (nothing in a `.yap-workspace`, `yap.` in
/// the `settings` of a `.code-workspace`, which is added only if `edit` leaves something in it).
pub(crate) fn edit_settings(
    path: &Path,
    object: &mut Map<String, Value>,
    edit: impl FnOnce(&mut Map<String, Value>, &str),
) -> Result<(), String> {
    match format_of(path) {
        Some(Format::Yap) => edit(object, ""),
        Some(Format::Code) => {
            let had = object.contains_key(CODE_SETTINGS);
            let slot = object.entry(CODE_SETTINGS).or_insert_with(|| Value::Object(Map::new()));
            let Value::Object(settings) = slot else { return Err("its settings should be an object".to_owned()) };
            edit(settings, CODE_PREFIX);
            if !had && settings.is_empty() {
                object.shift_remove(CODE_SETTINGS);
            }
        }
        None => return Err(format!("a Workspace file's name ends in .{YAP} or .{CODE}")),
    }
    Ok(())
}

/// The Workspace file at `path`, holding `text`, with `folder` added at the end of its `folders`,
/// relative to the file: the text to write. As the Settings Card's edits, it drops comments.
pub(crate) fn with_folder(path: &Path, text: &str, folder: &Path) -> Result<String, WorkspaceFileError> {
    let error = |message: String| WorkspaceFileError::Save { path: path.to_path_buf(), message };
    let mut object = jsonc::parse_object(text).map_err(error)?;
    let entry = serde_json::json!({ "path": relative_to(folder, &folder_of(path)) });
    match object.entry("folders").or_insert_with(|| Value::Array(Vec::new())) {
        Value::Array(folders) => folders.push(entry),
        _ => return Err(error("its folders should be a list".to_owned())),
    }
    let mut text = serde_json::to_string_pretty(&object).map_err(|e| error(e.to_string()))?;
    text.push('\n');
    Ok(text)
}

/// What a Workspace file says, its paths resolved against the folder it's in.
#[derive(Debug, Clone, Default)]
pub(crate) struct Contents {
    pub(crate) folders: Vec<Folder>,
    pub(crate) ignore: Vec<String>,
    pub(crate) settings: Layer,
    variables: BTreeMap<String, String>,
    /// The env file it names.
    env_file: Option<PathBuf>,
    /// The bad values in it, each of which was ignored.
    pub(crate) problems: Vec<String>,
    /// yap's settings as they're written in it.
    raw: Map<String, Value>,
}

impl Contents {
    /// What a Workspace without a file would say: its one Folder.
    pub(crate) fn of_folder(root: &Path) -> Self {
        Self { folders: vec![Folder::new(root)], ..Self::default() }
    }

    /// What the Workspace file at `path`, holding `text`, says.
    pub(crate) fn parse(path: &Path, text: &str) -> Result<Self, WorkspaceFileError> {
        let error = |message: String| WorkspaceFileError::Open { path: path.to_path_buf(), message };
        let format =
            format_of(path).ok_or_else(|| error(format!("a Workspace file's name ends in .{YAP} or .{CODE}")))?;
        let object = jsonc::parse_object(text).map_err(error)?;
        let dir = folder_of(path);
        let mut problems = Vec::new();

        let listed = match object.get("folders") {
            Some(Value::Array(listed)) => listed.as_slice(),
            Some(_) => return Err(error("folders should be a list".to_owned())),
            None => &[],
        };
        let mut folders = Vec::new();
        for entry in listed {
            match entry.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()) {
                Some(listed) => {
                    let name = entry.get("name").and_then(Value::as_str).map(str::to_owned);
                    folders.push(Folder { path: normal(&dir.join(listed)), name: name.filter(|n| !n.is_empty()) });
                }
                None => problems.push(format!("a Folder needs a path: {entry}")),
            }
        }
        if folders.is_empty() {
            return Err(error("it lists no Folders".to_owned()));
        }

        let mut raw = Map::new();
        for key in ["environment", "ignore"].iter().chain(settings::KEYS) {
            let value = match format {
                Format::Yap => object.get(*key),
                Format::Code => object.get(CODE_SETTINGS).and_then(|s| s.get(format!("{CODE_PREFIX}{key}"))),
            };
            if let Some(value) = value {
                raw.insert((*key).to_owned(), value.clone());
            }
        }
        let mut settings = Layer::read(|key| raw.get(key), &mut problems);
        settings.plugins = match format {
            Format::Yap => settings::plugin_objects(object.iter().map(|(key, value)| (key.as_str(), value))),
            Format::Code => settings::plugin_objects(
                object
                    .get(CODE_SETTINGS)
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter_map(|(key, value)| Some((key.strip_prefix(CODE_PREFIX)?, value))),
            ),
        };
        let ignore = read_ignore(raw.get("ignore"), &mut problems);
        let (variables, env_file) = read_environment(raw.get("environment"), &dir, &mut problems);
        Ok(Self { folders, ignore, settings, variables, env_file, problems, raw })
    }

    /// The environment of a new Terminal, read now, for the Workspace file at `path`: the env
    /// file's variables, with `environment.variables` over them. Also says what's wrong with the
    /// env file, the rest of which still counts.
    pub(crate) fn environment(&self, path: &Path) -> (Vec<(String, String)>, Vec<String>) {
        let mut variables = Vec::new();
        let mut problems = Vec::new();
        if let Some(file) = self.env_file_in_use(path) {
            match std::fs::read_to_string(&file) {
                Ok(text) => {
                    let (read, bad) = dotenv::parse(&text);
                    variables = read;
                    problems.extend(bad.iter().map(|n| format!("line {n} of {} isn't KEY=value", file.display())));
                }
                Err(e) => problems.push(format!("can't read the env file {}: {e}", file.display())),
            }
        }
        variables.extend(self.variables.iter().map(|(k, v)| (k.clone(), v.clone())));
        variables.retain(|(key, _)| !OWN_VARIABLES.contains(&key.as_str()));
        (variables, problems)
    }

    /// The env file the Workspace file at `path` loads: the one it names, else the one named after
    /// it, if there is one.
    fn env_file_in_use(&self, path: &Path) -> Option<PathBuf> {
        self.env_file.clone().or_else(|| Some(default_env_file(path)).filter(|file| file.is_file()))
    }

    /// Writes the Workspace file `to`, saying what these contents, read from the file `from` (if
    /// they came from one), say. Over a file that exists only with `force`; in a `.code-workspace`,
    /// what isn't yap's stays.
    pub(crate) fn save(&self, from: Option<&Path>, to: &Path, force: bool) -> Result<(), WorkspaceFileError> {
        let format = format_of(to).ok_or_else(|| WorkspaceFileError::Extension(to.to_path_buf()))?;
        let error = |message: String| WorkspaceFileError::Save { path: to.to_path_buf(), message };
        let existing = match std::fs::read_to_string(to) {
            Ok(_) if !force => return Err(WorkspaceFileError::Exists(to.to_path_buf())),
            Ok(text) if format == Format::Code => jsonc::parse_object(&text).map_err(error)?,
            Ok(_) => Map::new(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
            Err(e) => return Err(error(e.to_string())),
        };
        let dir = folder_of(to);
        let mut object = existing;
        let folder = |f: &Folder| {
            let mut entry = Map::new();
            entry.insert("path".to_owned(), relative_to(&f.path, &dir).into());
            if let Some(name) = &f.name {
                entry.insert("name".to_owned(), name.as_str().into());
            }
            Value::Object(entry)
        };
        object.insert("folders".to_owned(), self.folders.iter().map(folder).collect());
        let yaps = self.settings_for(from, to);
        match format {
            Format::Yap => object.extend(yaps),
            Format::Code => {
                let mut settings = match object.remove(CODE_SETTINGS) {
                    Some(Value::Object(settings)) => settings,
                    _ => Map::new(),
                };
                // yap's own and Plugins' settings are replaced; a deeper `yap.a.b` isn't one of them.
                settings.retain(|key, _| key.strip_prefix(CODE_PREFIX).is_none_or(|rest| rest.contains('.')));
                settings.extend(yaps.into_iter().map(|(key, value)| (format!("{CODE_PREFIX}{key}"), value)));
                if !settings.is_empty() {
                    object.insert(CODE_SETTINGS.to_owned(), Value::Object(settings));
                }
            }
        }
        let mut text = serde_json::to_string_pretty(&object).map_err(|e| error(e.to_string()))?;
        text.push('\n');
        std::fs::write(to, text).map_err(|e| error(e.to_string()))
    }

    /// yap's settings, as the Workspace file `to` should hold them: the env file they use stays the
    /// same one.
    fn settings_for(&self, from: Option<&Path>, to: &Path) -> Map<String, Value> {
        let mut yaps = self.raw.clone();
        let in_use = from.and_then(|from| self.env_file_in_use(from));
        let named = in_use.filter(|file| *file != default_env_file(to)).map(|file| relative_to(&file, &folder_of(to)));
        let mut environment = match yaps.shift_remove("environment") {
            Some(Value::Object(environment)) => environment,
            _ => Map::new(),
        };
        environment.shift_remove("file");
        if let Some(named) = named {
            environment.insert("file".to_owned(), named.into());
        }
        if !environment.is_empty() {
            yaps.insert("environment".to_owned(), Value::Object(environment));
        }
        yaps.extend(self.settings.plugins.clone());
        yaps
    }
}

/// The patterns in `ignore`.
fn read_ignore(value: Option<&Value>, problems: &mut Vec<String>) -> Vec<String> {
    let Some(value) = value else { return Vec::new() };
    let Some(listed) = value.as_array() else {
        problems.push(format!("ignore should be a list of patterns, not {value}"));
        return Vec::new();
    };
    let mut patterns = Vec::new();
    for pattern in listed {
        let good = pattern.as_str().filter(|p| ignore::gitignore::GitignoreBuilder::new("").add_line(None, p).is_ok());
        match good {
            Some(pattern) => patterns.push(pattern.to_owned()),
            None => problems.push(format!("ignore should hold patterns as in .gitignore, not {pattern}")),
        }
    }
    patterns
}

/// The variables and the env file in `environment`, whose path is relative to `dir`.
fn read_environment(
    value: Option<&Value>,
    dir: &Path,
    problems: &mut Vec<String>,
) -> (BTreeMap<String, String>, Option<PathBuf>) {
    let mut variables = BTreeMap::new();
    let Some(value) = value else { return (variables, None) };
    let Some(environment) = value.as_object() else {
        problems.push(format!("environment should be an object with variables or a file, not {value}"));
        return (variables, None);
    };
    match environment.get("variables") {
        Some(Value::Object(listed)) => {
            for (key, value) in listed {
                match value.as_str().filter(|v| dotenv::is_name(key) && !v.contains('\0')) {
                    Some(value) => drop(variables.insert(key.clone(), value.to_owned())),
                    None => problems.push(format!("the variable {key} should be a string, not {value}")),
                }
            }
        }
        Some(value) => problems.push(format!("environment.variables should be an object, not {value}")),
        None => {}
    }
    let file = environment.get("file").and_then(|value| {
        let file = value.as_str().filter(|f| !f.is_empty());
        if file.is_none() {
            problems.push(format!("environment.file should be the path of an env file, not {value}"));
        }
        file.map(|file| normal(&dir.join(file)))
    });
    (variables, file)
}

/// The env file named after the Workspace file at `path`, next to it: `sb.wat.env` for
/// `sb.wat.yap-workspace`.
fn default_env_file(path: &Path) -> PathBuf {
    path.with_extension("env")
}

fn folder_of(path: &Path) -> PathBuf {
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// `path` without `.` and `..`, taken as written: what it names needn't exist.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => drop(out.pop()),
            part => out.push(part),
        }
    }
    out
}

/// `path` as it's written in a file in `dir`: `.` for `dir` itself. Both are absolute.
fn relative_to(path: &Path, dir: &Path) -> String {
    let (path, dir) = (normal(path), normal(dir));
    let shared = path.components().zip(dir.components()).take_while(|(a, b)| a == b).count();
    let up = dir.components().skip(shared).map(|_| Component::ParentDir);
    let parts: PathBuf = up.chain(path.components().skip(shared)).collect();
    if parts.as_os_str().is_empty() { ".".to_owned() } else { parts.to_string_lossy().into_owned() }
}
