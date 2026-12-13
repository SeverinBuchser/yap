//! Seam A: reloading the Workspace's environment in a Terminal (ADR 0019), with real zsh, bash and
//! fish and their shell integration in a real PTY.

mod common;

use common::session::{Home, Running, wait_until};
use yap_core::{Program, Reloaded, Running as Runs, ShellIntegration};

fn integration(home: &Home) -> ShellIntegration {
    ShellIntegration::install(&home.path().join("integration")).unwrap()
}

/// `variables` as the environment reload takes them.
fn vars(variables: &[(&str, &str)]) -> Vec<(String, String)> {
    variables.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
}

/// `shell` (a program on `PATH`) with yap's shell integration and the Workspace's `variables`, in
/// `home`, waiting at its prompt.
fn shell(home: &Home, shell: &str, variables: &[(&str, &str)]) -> Running {
    let program = home.program(Program::new(shell).arg("-l")).environment(vars(variables));
    let running = Running::start(&program.with_integration(&integration(home)));
    wait_until(
        || running.session.running().is_some_and(|r| matches!(r, Runs::Prompt { .. })),
        &format!("{shell} never reached its prompt"),
    );
    running
}

fn zsh(home: &Home, variables: &[(&str, &str)]) -> Running {
    shell(home, "/bin/zsh", variables)
}

/// Runs `line` at the shell's prompt and waits for its output to hold `expected`.
fn expect(running: &Running, line: &str, expected: &str) {
    running.session.write(format!("{line}\r").as_bytes()).unwrap();
    running.wait_for_output(expected);
}

#[test]
fn a_shell_at_its_prompt_reloads_at_once() {
    let home = Home::new();
    let running = zsh(&home, &[("GREETING", "old")]);

    let reloaded = running.session.reload_environment(&vars(&[("GREETING", "new")])).unwrap();

    assert_eq!(reloaded, Reloaded::Loaded);
    expect(&running, "echo \"[$GREETING]\"", "[new]");
}

#[test]
fn a_variable_gone_from_the_environment_is_unset() {
    let home = Home::new();
    let running = zsh(&home, &[("KEPT", "1"), ("GONE", "1")]);

    running.session.reload_environment(&vars(&[("KEPT", "2")])).unwrap();

    expect(&running, "echo \"[${GONE-unset}] [$KEPT]\"", "[unset] [2]");
}

#[test]
fn a_variable_yap_didnt_set_is_never_touched() {
    let home = Home::new();
    let running = zsh(&home, &[]);
    expect(&running, "export MINE=by-hand; echo export''ed", "exported");

    running.session.reload_environment(&vars(&[("OTHER", "1")])).unwrap();
    running.session.reload_environment(&vars(&[])).unwrap();

    expect(&running, "echo \"[$MINE]\"", "[by-hand]");
}

#[test]
fn a_variable_exported_by_hand_over_yaps_takes_the_files_value_again() {
    let home = Home::new();
    let running = zsh(&home, &[("GREETING", "file")]);
    expect(&running, "export GREETING=by-hand; echo export''ed", "exported");

    running.session.reload_environment(&vars(&[("GREETING", "file")])).unwrap();

    expect(&running, "echo \"[$GREETING]\"", "[file]");
}

#[test]
fn a_value_reaches_the_shell_word_for_word_whatever_it_quotes() {
    let home = Home::new();
    let running = zsh(&home, &[]);
    let value = "it's \"$HOME\" `date` \\n; rm -rf / \nsecond line";

    running.session.reload_environment(&vars(&[("ODD", value)])).unwrap();

    expect(&running, "print -r -- \"[$ODD]\"", &format!("[{}]", value.replace('\n', "\r\n")));
}

#[test]
fn nothing_the_reload_does_lands_in_the_shells_history() {
    let home = Home::new();
    let running = zsh(&home, &[]);
    expect(&running, "echo before", "before");

    running.session.reload_environment(&vars(&[("GREETING", "new")])).unwrap();

    expect(&running, "fc -ln -1 | tr a-z A-Z", "ECHO BEFORE");
}

#[test]
fn the_reload_keeps_yaps_claude_code_plugin_after_the_plugin_folders_you_set() {
    let home = Home::new();
    let program =
        home.program(Program::new("/bin/zsh").arg("-l")).with_claude_plugin(std::path::Path::new("/yap/plugin"));
    let running = Running::start(&program.with_integration(&integration(&home)));
    wait_until(|| matches!(running.session.running(), Some(Runs::Prompt { .. })), "zsh never reached its prompt");

    running.session.reload_environment(&vars(&[("CLAUDE_CODE_PLUGIN_DIRS", "/yours")])).unwrap();

    expect(&running, "echo \"dirs:$CLAUDE_CODE_PLUGIN_DIRS.\"", "dirs:/yours:/yap/plugin.");
}

#[test]
fn a_busy_shell_reloads_at_its_next_prompt() {
    let home = Home::new();
    let running = zsh(&home, &[("GREETING", "old")]);
    running.session.write(b"cat\r").unwrap();
    wait_until(|| running.session.running() == Some(Runs::Program { name: "cat".into() }), "cat never ran");

    let reloaded = running.session.reload_environment(&vars(&[("GREETING", "new")])).unwrap();
    assert_eq!(reloaded, Reloaded::Waits { name: "cat".into() });
    assert!(running.session.overview().reload_waits, "the Session didn't say it waits to reload");
    running.session.write(b"\x04").unwrap();

    wait_until(|| !running.session.overview().reload_waits, "the shell never reloaded at its prompt");
    expect(&running, "echo \"[$GREETING]\"", "[new]");
}

#[test]
fn reloading_again_replaces_the_reload_a_busy_shell_waits_for() {
    let home = Home::new();
    let running = zsh(&home, &[("FIRST", "1")]);
    running.session.write(b"cat\r").unwrap();
    wait_until(|| running.session.running() == Some(Runs::Program { name: "cat".into() }), "cat never ran");

    running.session.reload_environment(&vars(&[("SECOND", "2")])).unwrap();
    running.session.reload_environment(&vars(&[("THIRD", "3")])).unwrap();
    running.session.write(b"\x04").unwrap();

    wait_until(|| !running.session.overview().reload_waits, "the shell never reloaded at its prompt");
    expect(&running, "echo \"[${FIRST-}${SECOND-}${THIRD-}]\"", "[3]");
    assert_eq!(running.output().matches("\x1b]6973;env;").count(), 1, "the shell loaded more than one reload");
}

#[test]
fn a_program_without_shell_integration_is_unreachable() {
    let home = Home::new();
    let running = Running::start(&home.program(Program::new("/bin/cat")).with_integration(&integration(&home)));
    wait_until(|| running.session.foreground_name().is_some(), "cat never ran");

    let reloaded = running.session.reload_environment(&vars(&[("GREETING", "new")])).unwrap();

    assert_eq!(reloaded, Reloaded::Unreachable { name: "cat".into() });
    assert!(!running.session.overview().reload_waits, "an unreachable Session waits to reload");
}

/// Where `name` is on the tests' own `PATH`, if it's installed.
fn installed(name: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path).map(|dir| dir.join(name)).find(|file| file.is_file())?;
    Some(found.to_string_lossy().into_owned())
}

/// Whether the shell at `path` can bind the reload key: bash 3 (macOS's `/bin/bash`) can't.
fn binds_keys(path: &str) -> bool {
    let version = std::process::Command::new(path).args(["-c", "echo ${BASH_VERSINFO[0]}"]).output().unwrap();
    String::from_utf8_lossy(&version.stdout).trim().parse::<u32>().map_or(true, |major| major >= 4)
}

/// Reloads the shell at `path`, which unsets a variable and sets another: at its prompt at once
/// when it binds the reload key, else at its next prompt.
fn reloads(path: &str) {
    let home = Home::new();
    let program = home.program(Program::new(path).arg("-l")).environment(vars(&[("GONE", "1")]));
    // fish 4 waits for the terminal to answer what it asks, as xterm.js does and a test can't.
    let program = program.env("fish_features", "no-query-term");
    let running = Running::start(&program.with_integration(&integration(&home)));
    running.session.write(b"echo st''arted\r").unwrap();
    running.wait_for_output("started");
    if binds_keys(path) {
        wait_until(
            || matches!(running.session.running(), Some(Runs::Prompt { .. })),
            "the shell never reached its prompt",
        );
    }

    let reloaded = running.session.reload_environment(&vars(&[("GREETING", "new")])).unwrap();

    if binds_keys(path) {
        assert_eq!(reloaded, Reloaded::Loaded);
    } else {
        running.session.write(b"\r").unwrap();
        wait_until(|| !running.session.overview().reload_waits, &format!("{path} never reloaded"));
    }
    expect(&running, "echo \"[$GREETING]\" \"[$GONE]\"", "[new] []");
}

#[test]
fn bash_reloads_the_environment() {
    reloads(&installed("bash").expect("bash is installed"));
}

#[test]
fn fish_reloads_the_environment() {
    // fish isn't on every development machine; CI has it on Linux.
    let Some(fish) = installed("fish") else {
        eprintln!("skipped: fish isn't installed");
        return;
    };
    reloads(&fish);
}
