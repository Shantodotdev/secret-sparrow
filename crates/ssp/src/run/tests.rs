//! Runs with real processes. The test binary starts itself as `ssp`, see [`helper`].

use super::*;
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Child, Command, Output, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

const SPEC: &str = "SSP_TEST_SPEC";
/// Printed by the helper before the run, to cut off what the test harness printed.
const MARK: &str = "<<run>>";
const SECRET: &str = "invented-s3cret value/42";
const SECRET_BASE64: &str = "aW52ZW50ZWQtczNjcmV0IHZhbHVlLzQy";

/// Not a test by itself: with `SSP_TEST_SPEC` set it behaves like `ssp run`.
#[test]
fn helper() {
    let Ok(path) = std::env::var(SPEC) else { return };
    let spec: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let text = |value: &serde_json::Value| value.as_str().map(str::to_owned);
    let mut argv: Vec<OsString> =
        spec["argv"].as_array().unwrap().iter().filter_map(text).map(Into::into).collect();
    let plan_values = vec![
        NamedValue { name: "API_KEY".into(), value: SECRET.into() },
        NamedValue { name: "PIN".into(), value: "1234".into() },
    ];

    println!("{MARK}");
    let code = resolve_program(&argv[0]).and_then(|program| {
        argv[0] = program.into_os_string();
        run(RunPlan {
            argv,
            values: plan_values,
            masked: spec["masked"].as_bool().unwrap(),
            env_file: text(&spec["env_file"]).map(Into::into),
            vars: vec![("SSP_STAGE".into(), "dev".into()), ("API_KEY".into(), "plain".into())],
        })
    });
    std::process::exit(code.unwrap_or_else(|error| {
        eprintln!("ssp: {error}");
        error.exit_code()
    }));
}

/// A folder for one test, with a runtime folder inside.
struct Setup {
    folder: tempfile::TempDir,
    masked: bool,
    env_file: Option<&'static str>,
}

impl Setup {
    fn new() -> Self {
        Self { folder: tempfile::tempdir().unwrap(), masked: true, env_file: None }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn spec(&self, argv: &[&str]) -> PathBuf {
        let path = self.path("spec.json");
        let spec = serde_json::json!({
            "argv": argv, "masked": self.masked, "env_file": self.env_file,
        });
        fs::write(&path, spec.to_string()).unwrap();
        path
    }

    fn command(&self, argv: &[&str]) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(helper_args())
            .env(SPEC, self.spec(argv))
            .env("XDG_RUNTIME_DIR", self.folder.path())
            .current_dir(self.folder.path())
            // Its own group, so a test run from a terminal behaves like one without.
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn run(&self, argv: &[&str]) -> (Option<i32>, String, String) {
        outcome(self.command(argv).output().unwrap())
    }

    fn sh(&self, script: &str) -> (Option<i32>, String, String) {
        self.run(&["sh", "-c", script])
    }

    /// Starts a run and waits until the child says `ready`.
    fn start(&self, script: &str) -> (Child, BufReader<std::process::ChildStdout>) {
        let mut child = self.command(&["sh", "-c", script]).spawn().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains("ready") {
            line.clear();
            assert!(output.read_line(&mut line).unwrap() > 0, "the child ended early");
        }
        (child, output)
    }

    fn run_folders(&self) -> usize {
        fs::read_dir(self.path("secret-sparrow")).map_or(0, |entries| entries.count())
    }
}

fn helper_args() -> [&'static str; 4] {
    ["run::tests::helper", "--exact", "--nocapture", "--quiet"]
}

fn after_mark(text: &str) -> String {
    text.split_once(MARK).map_or(text, |(_, rest)| rest.trim_start_matches(['\r', '\n'])).to_owned()
}

fn outcome(output: Output) -> (Option<i32>, String, String) {
    let out = after_mark(&String::from_utf8_lossy(&output.stdout));
    let error = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code(), out, error)
}

fn signal(child: &Child, signal: Signal) {
    kill(Pid::from_raw(i32::try_from(child.id()).unwrap()), signal).unwrap();
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn pipes_show_names_instead_of_values() {
    let script = r#"
        echo "plain $API_KEY"
        printf %s "$API_KEY" | base64
        printf 'split invented-s3cr'; sleep 0.2; printf 'et value/42\n'
        printf '\033[31m%s\033[0m\n' "$API_KEY"
        echo "to stderr $API_KEY" >&2
        echo "stage $SSP_STAGE pin $PIN"
        test -t 1 || echo "no terminal"
        printf 'ends with invented-s3'
        exit 3"#;
    let (code, out, error) = Setup::new().sh(script);

    assert_eq!(code, Some(3));
    assert_eq!(
        out,
        "plain ‹API_KEY›\n‹API_KEY›\nsplit ‹API_KEY›\n\u{1b}[31m‹API_KEY›\u{1b}[0m\n\
         stage dev pin 1234\nno terminal\nends with invented-s3"
    );
    assert_eq!(error, "to stderr ‹API_KEY›\n");
}

#[test]
fn values_reach_the_child_and_only_its_environment() {
    let setup = Setup::new();
    let (code, out, _) = setup.sh(&format!(
        "test \"$API_KEY\" = '{SECRET}' && echo set; tr '\\0' ' ' </proc/$$/cmdline | \
         grep -c s3cret; printf %s \"$API_KEY\" | base64"
    ));

    assert_eq!(code, Some(0));
    // The script itself names the value here, so the command line holds it once: ours.
    assert_eq!(out, "set\n1\n‹API_KEY›\n");
    assert!(!out.contains(SECRET_BASE64));
}

#[test]
fn exit_codes_and_death_by_signal_are_passed_on() {
    let setup = Setup::new();
    assert_eq!(setup.sh("exit 42").0, Some(42));
    assert_eq!(setup.sh("kill -TERM $$").0, Some(128 + 15));
    assert_eq!(setup.sh("kill -KILL $$").0, Some(128 + 9));
    assert_eq!(setup.sh("kill -PIPE $$; echo ignored").0, Some(128 + 13));

    assert_eq!(setup.run(&["ssp-test-no-such-program"]).0, Some(127));
    assert_eq!(setup.run(&["./no-such-program"]).0, Some(127));
    fs::write(setup.path("data"), "not a program").unwrap();
    assert_eq!(setup.run(&["./data"]).0, Some(126));
    fs::write(setup.path("bad"), "#!/no/such/interpreter\n").unwrap();
    fs::set_permissions(setup.path("bad"), std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .unwrap();
    assert_eq!(setup.run(&["./bad"]).0, Some(127));
}

#[test]
fn unmasked_runs_replace_the_process() {
    let mut setup = Setup::new();
    setup.masked = false;
    let child = setup.command(&["sh", "-c", "echo \"$$ $API_KEY\""]).spawn().unwrap();
    let id = child.id();
    let (code, out, _) = outcome(child.wait_with_output().unwrap());

    assert_eq!((code, out), (Some(0), format!("{id} {SECRET}\n")));
}

#[test]
fn signals_reach_the_child() {
    for (number, name) in [
        (Signal::SIGINT, "INT"),
        (Signal::SIGTERM, "TERM"),
        (Signal::SIGHUP, "HUP"),
        (Signal::SIGQUIT, "QUIT"),
        (Signal::SIGUSR1, "USR1"),
        (Signal::SIGUSR2, "USR2"),
    ] {
        for masked in [true, false] {
            let mut setup = Setup::new();
            setup.masked = masked;
            // A dev server that cleans up when it is asked to stop.
            let (mut child, mut output) = setup.start(&format!(
                "trap 'echo stopping; exit 7' {name}; echo ready; while :; do sleep 0.05; done"
            ));

            signal(&child, number);
            let mut rest = String::new();
            output.read_to_string(&mut rest).unwrap();

            assert_eq!(child.wait().unwrap().code(), Some(7), "{name}");
            assert_eq!(rest, "stopping\n", "{name}");
        }
    }
}

#[test]
fn an_interrupted_program_ends_the_run_by_the_same_signal() {
    for (number, masked) in
        [(Signal::SIGINT, true), (Signal::SIGINT, false), (Signal::SIGQUIT, true)]
    {
        let mut setup = Setup::new();
        setup.masked = masked;
        setup.env_file = Some(".env");
        let (mut child, _output) = setup.start("echo ready; exec sleep 20");

        signal(&child, number);

        assert_eq!(child.wait().unwrap().signal(), Some(number as i32), "{number} {masked}");
        assert_eq!(setup.run_folders(), 0);
        assert!(fs::symlink_metadata(setup.path(".env")).is_err());
    }
}

#[test]
fn control_c_stops_a_shell_loop_around_the_run() {
    let script = "for i in 1 2 3; do $SSP; echo after$i; done; echo end";
    let setup = Setup::new();
    let mut terminal = Terminal::shell(&setup, &["-c"], script);
    terminal.expect("ready");
    terminal.send(b"\x03");
    terminal.code();
    assert!(!terminal.text().contains("after1"), "{:?}", terminal.text());

    // With the output in pipes, the terminal signals the whole group itself.
    let script = "for i in 1 2 3; do $SSP >out; echo after$i; done; echo end";
    let setup = Setup::new();
    let mut terminal = Terminal::shell(&setup, &["-c"], script);
    wait_until("the child", || {
        fs::read_to_string(setup.path("out")).is_ok_and(|out| out.contains("ready"))
    });
    terminal.send(b"\x03");
    terminal.code();
    assert!(!terminal.text().contains("after1"), "{:?}", terminal.text());
}

#[test]
fn programs_left_behind_do_not_hang_the_run() {
    let setup = Setup::new();
    let start = Instant::now();
    let (code, out, _) = setup.sh("sleep 20 & echo \"done $API_KEY\"");
    assert_eq!((code, out.as_str()), (Some(0), "done ‹API_KEY›\n"));
    assert!(start.elapsed() < Duration::from_secs(8));

    // One that never falls silent is left after a while too.
    let start = Instant::now();
    let (code, _, _) =
        setup.sh("(i=0; while [ $i -lt 300 ]; do echo tick; sleep 0.1; i=$((i+1)); done) &");
    assert_eq!(code, Some(0));
    assert!(start.elapsed() < Duration::from_secs(15));
}

#[test]
fn a_reader_that_goes_away_ends_the_run_quietly() {
    let setup = Setup::new();
    let mut child = setup.command(&["sh", "-c", "exec yes \"$API_KEY\""]).spawn().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while !line.contains("API_KEY") {
        line.clear();
        output.read_line(&mut line).unwrap();
    }
    drop(output);

    let (code, _, error) = outcome(child.wait_with_output().unwrap());
    assert_eq!(code, Some(128 + 13));
    assert_eq!(error, "");
}

#[test]
fn a_nohup_signal_stays_ignored() {
    let setup = Setup::new();
    let spec = setup.spec(&["sh", "-c", "kill -HUP $$; echo alive"]);
    let output = Command::new("sh")
        .args(["-c", "trap '' HUP; exec \"$0\" \"$@\""])
        .arg(std::env::current_exe().unwrap())
        .args(helper_args())
        .env(SPEC, spec)
        .output()
        .unwrap();

    assert_eq!(outcome(output).1, "alive\n");
}

#[test]
fn the_env_file_is_there_for_the_run_and_gone_after() {
    let mut setup = Setup::new();
    setup.env_file = Some(".env");
    let (code, out, error) = setup.sh("cat .env; cat \"$SSP_ENV_FILE\"; test -L .env && echo link");

    assert_eq!(code, Some(0), "{error}");
    let line = "API_KEY='‹API_KEY›'\nPIN='1234'\n";
    assert_eq!(out, format!("{line}{line}link\n"));
    assert!(fs::symlink_metadata(setup.path(".env")).is_err());
    assert_eq!(setup.run_folders(), 0);

    // A program that does not start leaves nothing either.
    assert_eq!(setup.run(&["./spec.json"]).0, Some(126));
    assert!(fs::symlink_metadata(setup.path(".env")).is_err());
    assert_eq!(setup.run_folders(), 0);

    // Unmasked, the child keeps our streams, and the file is removed all the same.
    setup.masked = false;
    let (code, out, _) = setup.sh("cat .env; exit 6");
    assert_eq!(code, Some(6));
    assert_eq!(out, format!("API_KEY='{SECRET}'\nPIN='1234'\n"));
    assert_eq!(setup.run_folders(), 0);

    fs::write(setup.path(".env"), "mine").unwrap();
    let (code, out, error) = setup.sh("echo ran");
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(fs::read_to_string(setup.path(".env")).unwrap(), "mine");
}

#[test]
fn signals_remove_the_env_file_and_a_killed_run_is_swept() {
    let mut setup = Setup::new();
    setup.env_file = Some(".env");

    let (mut child, _output) = setup.start("echo ready; exec sleep 20");
    signal(&child, Signal::SIGTERM);
    assert_eq!(child.wait().unwrap().code(), Some(128 + 15));
    assert_eq!(setup.run_folders(), 0);
    assert!(fs::symlink_metadata(setup.path(".env")).is_err());

    let (mut child, _output) = setup.start("echo ready; exec sleep 5");
    signal(&child, Signal::SIGKILL);
    child.wait().unwrap();
    assert_eq!(setup.run_folders(), 1);
    assert!(setup.path(".env").exists());

    setup.env_file = None;
    assert_eq!(setup.sh("exit 0").0, Some(0));
    assert_eq!(setup.run_folders(), 0);
    assert!(fs::symlink_metadata(setup.path(".env")).is_err());
}

/// A terminal like the user's, with `ssp` or a shell in it.
struct Terminal {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    seen: Arc<Mutex<Vec<u8>>>,
    reader: thread::JoinHandle<()>,
}

impl Terminal {
    fn new(setup: &Setup, mut command: CommandBuilder) -> Self {
        let size = PtySize { rows: 31, cols: 99, pixel_width: 0, pixel_height: 0 };
        let pair = native_pty_system().openpty(size).unwrap();
        command.cwd(setup.folder.path());
        command.env("XDG_RUNTIME_DIR", setup.folder.path());
        let child = pair.slave.spawn_command(command).unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        let seen: Arc<Mutex<Vec<u8>>> = Arc::default();
        let store = Arc::clone(&seen);
        let reader = thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(count @ 1..) = reader.read(&mut buffer) {
                store.lock().unwrap().extend_from_slice(&buffer[..count]);
            }
        });
        let writer = pair.master.take_writer().unwrap();

        Self { master: pair.master, writer, child, seen, reader }
    }

    /// `ssp run -- sh -c script` in a new terminal.
    fn run(setup: &Setup, script: &str) -> Self {
        let mut command = CommandBuilder::new(std::env::current_exe().unwrap());
        command.args(helper_args());
        command.env(SPEC, setup.spec(&["sh", "-c", script]));

        Self::new(setup, command)
    }

    /// A shell in a new terminal, with `$SSP` to start the helper from.
    fn shell(setup: &Setup, argv: &[&str], script: &str) -> Self {
        let mut command = CommandBuilder::new("/bin/bash");
        command.args(["--norc", "--noprofile"]);
        command.args(argv);
        command.arg(script);
        command.env(SPEC, setup.spec(&["sh", "-c", "echo ready; read line; echo \"got $line\""]));
        command.env(
            "SSP",
            format!("{} {}", std::env::current_exe().unwrap().display(), helper_args().join(" ")),
        );

        Self::new(setup, command)
    }

    fn text(&self) -> String {
        after_mark(&String::from_utf8_lossy(&self.seen.lock().unwrap()))
    }

    fn expect(&self, needle: &str) {
        let start = Instant::now();
        while !self.text().contains(needle) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "no {needle:?} in {:?}",
                self.text()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
    }

    fn code(&mut self) -> u32 {
        self.status().exit_code()
    }

    fn status(&mut self) -> portable_pty::ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                // All it wrote has been read once the reader reaches the end.
                wait_until("the end of the output", || self.reader.is_finished());
                return status;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "still running: {:?}", self.text());
            thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn the_child_of_a_terminal_run_has_a_terminal_of_the_same_size() {
    let setup = Setup::new();
    let mut terminal = Terminal::run(
        &setup,
        "test -t 0 && test -t 1 && test -t 2 && echo all-terminals; stty size; \
         : </dev/tty && echo has-tty; printf '\\033[31m%s\\033[0m\\n' \"$API_KEY\"; \
         trap 'stty size' WINCH; echo ready; read x; read x; exit 5",
    );
    terminal.expect("ready");
    let size = PtySize { rows: 42, cols: 120, pixel_width: 0, pixel_height: 0 };
    terminal.master.resize(size).unwrap();
    terminal.expect("42 120");
    terminal.send(b"\r\r");

    assert_eq!(terminal.code(), 5);
    let text = terminal.text();
    assert!(text.starts_with("all-terminals\r\n31 99\r\nhas-tty\r\n"), "{text:?}");
    assert!(text.contains("\u{1b}[31m‹API_KEY›\u{1b}[0m"), "{text:?}");
    assert!(!text.contains("s3cret"), "{text:?}");
}

#[test]
fn typed_text_shows_at_once_and_a_typed_value_stays_hidden() {
    let setup = Setup::new();
    let mut terminal = Terminal::run(&setup, "echo ready; read x; echo \"[$x]\"");
    terminal.expect("ready");

    terminal.send(b"i");
    terminal.expect("ready\r\ni");
    for byte in &SECRET.as_bytes()[1..] {
        terminal.send(&[*byte]);
        thread::sleep(Duration::from_millis(50));
    }
    terminal.send(b"\r");

    assert_eq!(terminal.code(), 0);
    assert!(terminal.text().contains("inv‹API_KEY›\r\n[‹API_KEY›]"), "{:?}", terminal.text());
}

#[test]
fn control_c_reaches_the_child() {
    let setup = Setup::new();
    let mut trapped = Terminal::run(&setup, "trap 'echo caught; exit 9' INT; echo ready; sleep 20");
    trapped.expect("ready");
    trapped.send(b"\x03");
    assert_eq!(trapped.code(), 9);
    assert!(trapped.text().contains("caught"));

    let mut plain = Terminal::run(&setup, "echo ready; exec sleep 20");
    plain.expect("ready");
    plain.send(b"\x03");
    assert_eq!(plain.status().signal(), Some("Interrupt"));

    let mut quit = Terminal::run(&setup, "echo ready; exec sleep 20");
    quit.expect("ready");
    quit.send(b"\x1c");
    assert_eq!(quit.status().signal(), Some("Quit"));
}

#[test]
fn control_z_stops_the_run_and_fg_resumes_it() {
    let setup = Setup::new();
    let mut shell = Terminal::shell(
        &setup,
        &["-i", "-c"],
        "set -m; $SSP; echo \"back $?\"; \
        read pause; fg >/dev/null; echo \"end $?\"",
    );
    shell.expect("ready");

    shell.send(b"\x1a");
    shell.expect("back 148");
    shell.send(b"\r");
    thread::sleep(Duration::from_millis(300));
    shell.send(b"hello\r");

    shell.expect("end 0");
    assert!(shell.text().contains("got hello"), "{:?}", shell.text());
}

#[test]
fn the_terminal_is_restored_after_the_run() {
    let setup = Setup::new();
    let script = "before=$(stty -g); $SSP; echo \"code $?\"; \
                  test \"$(stty -g)\" = \"$before\" && echo restored";
    let mut shell = Terminal::shell(&setup, &["-c"], script);
    shell.expect("ready");
    shell.send(b"x\r");
    shell.expect("restored");
}

#[test]
fn a_redirected_stderr_stays_apart() {
    let setup = Setup::new();
    let child = "test -t 2 || echo \"stderr is no terminal $API_KEY\" >&2; test -t 1 && echo ready";
    setup.spec(&["sh", "-c", child]);
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", "\"$0\" \"$@\" 2>errors"]);
    command.arg(std::env::current_exe().unwrap());
    command.args(helper_args());
    command.env(SPEC, setup.path("spec.json"));
    let mut shell = Terminal::new(&setup, command);

    assert_eq!(shell.code(), 0);
    shell.expect("ready");
    let errors = fs::read_to_string(setup.path("errors")).unwrap();
    assert_eq!(errors, "stderr is no terminal ‹API_KEY›\n");
}

#[test]
fn a_redirected_stdin_stays_apart() {
    let setup = Setup::new();
    setup.spec(&["sh", "-c", "test -t 0 || test ! -t 1 || cat"]);
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", "printf 'from a pipe\\001\\n' | \"$0\" \"$@\""]);
    command.arg(std::env::current_exe().unwrap());
    command.args(helper_args());
    command.env(SPEC, setup.path("spec.json"));
    let mut shell = Terminal::new(&setup, command);

    assert_eq!(shell.code(), 0);
    shell.expect("from a pipe\u{1}\r\n");
}

#[test]
fn a_shell_in_the_terminal_keeps_job_control() {
    let setup = Setup::new();
    let mut command = CommandBuilder::new(std::env::current_exe().unwrap());
    command.args(helper_args());
    command.env(SPEC, setup.spec(&["bash", "--norc", "--noprofile", "-i"]));
    let mut shell = Terminal::new(&setup, command);

    shell.send(b"echo ready-$((1+1)) $API_KEY\r");
    shell.expect("ready-2 ‹API_KEY›");
    shell.send(b"sleep 20\r");
    thread::sleep(Duration::from_millis(500));
    shell.send(b"\x1a");
    shell.expect("Stopped");
    shell.send(b"kill -9 %1; sleep 0.5; exit 4\r");

    assert_eq!(shell.code(), 4);
}
