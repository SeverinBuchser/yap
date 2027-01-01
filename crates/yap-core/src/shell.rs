//! Shell integration (ADR 0003): the scripts that make zsh, bash and fish print marks for their
//! prompt and each command, and run a command line yap hands them with the send key. yap injects
//! them without touching your dotfiles, quotes command lines the way each shell reads them, and
//! writes the Workspace's environment as a script each shell loads at its prompt (ADR 0019).

use std::path::{Path, PathBuf};

/// The key yap presses after writing a command line to the Session's prompt file: a sequence no
/// keyboard sends, bound by every script. It's a key of the kitty keyboard protocol, a character of
/// Unicode's Private Use Area, because fish 4 reads `CSI … ~` keys it doesn't know as nothing, and
/// so can't bind one.
pub(crate) const SEND_KEY: &[u8] = b"\x1b[59991u";

/// The key yap presses at the shell's prompt after writing the Session's env file: the shell loads
/// it then, rather than at its next prompt (ADR 0019). It's a key of the same kind as the send key.
pub(crate) const RELOAD_KEY: &[u8] = b"\x1b[59992u";

/// The scripts, as files under the integration's folder.
const FILES: &[(&str, &str)] = &[
    ("zsh/.zshenv", include_str!("../shell/zsh/.zshenv")),
    ("zsh/yap.zsh", include_str!("../shell/zsh/yap.zsh")),
    ("bash/yap.bash", include_str!("../shell/bash/yap.bash")),
    ("fish/fish/vendor_conf.d/yap.fish", include_str!("../shell/fish/yap.fish")),
];

/// Where fish looks for data when `XDG_DATA_DIRS` isn't set.
const DEFAULT_XDG_DATA_DIRS: &str = "/usr/local/share:/usr/share";

/// Why the shell integration couldn't be installed.
#[derive(Debug, thiserror::Error)]
#[error("can't install the shell integration in {path}: {message}")]
pub struct IntegrationError {
    path: PathBuf,
    message: String,
}

/// The shells yap integrates with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shell {
    Zsh,
    Bash,
    Fish,
}

impl Shell {
    /// The shell `program` (a name or a path) is, if yap integrates with it.
    pub(crate) fn of(program: &str) -> Option<Self> {
        match program.rsplit('/').next()? {
            "zsh" => Some(Self::Zsh),
            "bash" => Some(Self::Bash),
            "fish" => Some(Self::Fish),
            _ => None,
        }
    }

    /// The shell's name, as its process runs.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Zsh => "zsh",
            Self::Bash => "bash",
            Self::Fish => "fish",
        }
    }

    /// `words` as one command line this shell runs with exactly those words: each in single quotes
    /// unless it needs none.
    pub(crate) fn command_line(self, words: &[&str]) -> String {
        words.iter().map(|word| self.quote(word)).collect::<Vec<_>>().join(" ")
    }

    /// The script that loads reload `count` of the environment: sets each of `variables`, in
    /// order, and unsets each of `gone`. Its first line is `#<count>`, which the shell integration
    /// reads to tell whether it loaded it already. Every name is one `dotenv::is_name` accepts.
    pub(crate) fn environment_script(self, count: u64, variables: &[(String, String)], gone: &[String]) -> String {
        let mut script = format!("#{count}\n");
        for (name, value) in variables {
            let value = self.quote(value);
            script.push_str(&match self {
                Self::Zsh | Self::Bash => format!("export {name}={value}\n"),
                // fish keeps a `…PATH` variable as a list: `--path` splits the value at its `:`.
                Self::Fish if name.ends_with("PATH") => format!("set -gx --path {name} {value}\n"),
                Self::Fish => format!("set -gx {name} {value}\n"),
            });
        }
        for name in gone {
            script.push_str(&match self {
                Self::Zsh | Self::Bash => format!("unset {name}\n"),
                // `-g`: a function's own variable of the same name would be erased instead.
                Self::Fish => format!("set -eg {name}\n"),
            });
        }
        script
    }

    /// `word` as this shell reads it as one word, left bare when it needs no quotes.
    pub(crate) fn quote(self, word: &str) -> String {
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c);
        if !word.is_empty() && word.chars().all(plain) {
            return word.to_owned();
        }
        match self {
            // POSIX single quotes take everything literally but `'`, which closes them: `'\''`.
            Self::Zsh | Self::Bash => format!("'{}'", word.replace('\'', r"'\''")),
            // fish reads `\\` and `\'` inside single quotes as escapes.
            Self::Fish => format!("'{}'", word.replace('\\', r"\\").replace('\'', r"\'")),
        }
    }
}

/// yap's shell integration, installed in a folder of its own.
#[derive(Debug, Clone)]
pub struct ShellIntegration {
    dir: PathBuf,
}

impl ShellIntegration {
    /// Writes the scripts into `dir` (created if missing, its files replaced), which then also
    /// holds the Sessions' prompt files.
    pub fn install(dir: &Path) -> Result<Self, IntegrationError> {
        let error = |e: std::io::Error| IntegrationError { path: dir.to_path_buf(), message: e.to_string() };
        for (path, script) in FILES {
            let full = dir.join(path);
            if let Some(folder) = full.parent() {
                std::fs::create_dir_all(folder).map_err(error)?;
            }
            std::fs::write(&full, script).map_err(error)?;
        }
        Ok(Self { dir: dir.to_path_buf() })
    }

    /// The folder the Sessions' prompt files go in.
    pub(crate) fn prompts(&self) -> PathBuf {
        self.dir.join("prompts")
    }

    /// The environment and arguments that make `shell` read the integration, given the
    /// environment `env` the Program already sets, and the arguments it had. `inherited` reads
    /// yap's own environment.
    pub(crate) fn apply(
        &self,
        shell: Shell,
        args: &[String],
        env: &mut Vec<(String, String)>,
        inherited: impl Fn(&str) -> Option<String>,
    ) -> Vec<String> {
        let get = |key: &str, env: &[(String, String)]| {
            env.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.clone()).or_else(|| inherited(key))
        };
        match shell {
            Shell::Zsh => {
                if let Some(zdotdir) = get("ZDOTDIR", env) {
                    env.push(("YAP_ZDOTDIR".into(), zdotdir));
                }
                env.push(("ZDOTDIR".into(), self.dir.join("zsh").to_string_lossy().into_owned()));
                args.to_vec()
            }
            Shell::Bash => {
                // `--rcfile` counts only in a shell that isn't a login shell: the script reads the
                // login files itself.
                if args.iter().any(|a| a == "-l" || a == "--login") {
                    env.push(("YAP_BASH_LOGIN".into(), "1".into()));
                }
                let rcfile = self.dir.join("bash/yap.bash").to_string_lossy().into_owned();
                let rest = args.iter().filter(|a| *a != "-l" && *a != "--login" && *a != "-i").cloned();
                ["--rcfile".to_owned(), rcfile, "-i".to_owned()].into_iter().chain(rest).collect()
            }
            Shell::Fish => {
                let dirs = get("XDG_DATA_DIRS", env);
                env.push(("YAP_XDG_DATA_DIRS".into(), dirs.clone().unwrap_or_default()));
                let ours = self.dir.join("fish").to_string_lossy().into_owned();
                let theirs = dirs.filter(|d| !d.is_empty()).unwrap_or_else(|| DEFAULT_XDG_DATA_DIRS.to_owned());
                env.push(("XDG_DATA_DIRS".into(), format!("{ours}:{theirs}")));
                args.to_vec()
            }
        }
    }
}
