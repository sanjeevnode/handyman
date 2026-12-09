use std::time::{Duration, Instant};

use handyman_module::{AppLists, NeverTouch, StopFlag, Unseen};

use super::*;

fn step(json: &str) -> Step {
    serde_json::from_str(json).unwrap()
}

fn check(json: &str) -> Result<(), String> {
    Custom.check_step(&step(json))
}

/// Plans and runs a step the way the engine does, and returns what it reported.
fn act(step: &Step, stop: &StopFlag) -> (Result<(), String>, Vec<ItemOutcome>) {
    let never_touch = NeverTouch::empty();
    let cx = WorkContext {
        stop,
        conditions: &[],
        never_touch: &never_touch,
        now: jiff::Timestamp::now(),
        apps: AppLists::none(),
        own_files: handyman_module::OwnFiles::default(),
        prompt: &Unseen,
    };
    let plan = Custom.plan(step, &cx).unwrap();
    let mut reported = Vec::new();
    let result = Custom.act(step, &plan.items, &cx, &mut |_, outcome| reported.push(outcome));
    (result, reported)
}

fn shell(command: &str, extra: &str) -> Step {
    let command = serde_json::to_string(command).unwrap();
    step(&format!(
        r#"{{"type":"runCommand","shell":"commandPrompt","command":{command}{extra}}}"#
    ))
}

#[test]
fn a_command_is_required() {
    assert!(check(r#"{"type":"runCommand","shell":"powerShell","command":"robocopy C:\\notes D:\\notes"}"#).is_ok());
    assert_eq!(
        check(r#"{"type":"runCommand","shell":"powerShell","command":"  "}"#),
        Err("Type the command to run.".into())
    );
    assert_eq!(
        check(r#"{"type":"runCommand","shell":"program","command":""}"#),
        Err("Pick the program to run.".into())
    );
}

#[test]
fn time_limit_is_bounded() {
    assert!(check(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitMinutes":0}"#).is_err());
    assert!(check(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitMinutes":1441}"#).is_err());
    assert!(check(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitMinutes":1440}"#).is_ok());
    // Recipes saved before phase 7 gave it in seconds.
    assert!(check(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitSeconds":90000}"#).is_err());
    assert!(check(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitSeconds":300}"#).is_ok());
}

#[test]
fn the_time_limit_is_ten_minutes_unless_set() {
    let limit = |json: &str| settings::<RunCommand>(&step(json)).unwrap().time_limit();
    assert_eq!(
        limit(r#"{"type":"runCommand","shell":"program","command":"x"}"#),
        Duration::from_secs(600)
    );
    assert_eq!(
        limit(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitMinutes":2}"#),
        Duration::from_secs(120)
    );
    assert_eq!(
        limit(r#"{"type":"runCommand","shell":"program","command":"x","timeLimitSeconds":45}"#),
        Duration::from_secs(45)
    );
}

#[test]
fn durations_read_as_words() {
    assert_eq!(duration_words(Duration::from_secs(600)), "10 minutes");
    assert_eq!(duration_words(Duration::from_secs(60)), "1 minute");
    assert_eq!(duration_words(Duration::from_secs(45)), "45 seconds");
    assert_eq!(duration_words(Duration::from_secs(90)), "1 minute 30 seconds");
    assert_eq!(duration_words(Duration::from_secs(5400)), "1 hour 30 minutes");
    assert_eq!(duration_words(Duration::from_secs(86400)), "24 hours");
}

#[test]
fn the_plan_names_the_command() {
    let plan = |json: &str| {
        let never_touch = NeverTouch::empty();
        let stop = StopFlag::new();
        let cx = WorkContext {
            stop: &stop,
            conditions: &[],
            never_touch: &never_touch,
            now: jiff::Timestamp::now(),
            apps: AppLists::none(),
            own_files: handyman_module::OwnFiles::default(),
            prompt: &Unseen,
        };
        Custom.plan(&step(json), &cx)
    };
    let found = plan(r#"{"type":"runCommand","shell":"powerShell","command":"Get-Date"}"#).unwrap();
    assert_eq!(found.items.len(), 1);
    assert_eq!(found.items[0].change, Change::RunCommand);
    assert_eq!(found.items[0].detail.as_deref(), Some("PowerShell: Get-Date"));

    let program =
        plan(r#"{"type":"runCommand","shell":"program","command":"robocopy","arguments":"a b /MIR"}"#).unwrap();
    assert_eq!(program.items[0].detail.as_deref(), Some("robocopy a b /MIR"));

    // Nothing runs when the folder or the program isn't there.
    let folder = tempfile::tempdir().unwrap();
    let gone = serde_json::to_string(&folder.path().join("gone")).unwrap();
    let error = plan(&format!(
        r#"{{"type":"runCommand","shell":"powerShell","command":"x","workingFolder":{gone}}}"#
    ))
    .unwrap_err();
    assert!(error.starts_with("The folder to start in"), "{error}");
    let error = plan(&format!(
        r#"{{"type":"runCommand","shell":"program","command":{gone}}}"#
    ))
    .unwrap_err();
    assert!(error.starts_with("The program"), "{error}");
}

// The rest start real processes: through `sh` off Windows, and through Command Prompt and
// Windows PowerShell on Windows.
#[cfg(unix)]
mod running {
    use super::*;

    #[test]
    fn keeps_what_it_printed_from_both_streams() {
        let (result, reported) = act(&shell("echo one; echo two >&2; echo three", ""), &StopFlag::new());
        assert_eq!(result, Ok(()));
        assert_eq!(reported[0], ItemOutcome::Done { freed: 0 });
        let ItemOutcome::Output(text) = &reported[1] else {
            panic!("no output: {reported:?}");
        };
        let mut lines: Vec<&str> = text.lines().collect();
        lines.sort_unstable();
        assert_eq!(lines, ["one", "three", "two"]);
    }

    #[test]
    fn an_exit_code_other_than_0_fails_the_run() {
        let (result, reported) = act(&shell("echo nearly; exit 3", ""), &StopFlag::new());
        assert_eq!(result, Err("It ended with exit code 3.".into()));
        assert_eq!(
            reported[0],
            ItemOutcome::Failed("Command Prompt: echo nearly; exit 3 · It ended with exit code 3.".into())
        );
        assert_eq!(reported[1], ItemOutcome::Output("nearly".into()));
    }

    #[test]
    fn only_the_last_200_lines_are_kept() {
        let (_, reported) = act(
            &shell("i=1; while [ $i -le 250 ]; do echo $i; i=$((i+1)); done", ""),
            &StopFlag::new(),
        );
        let ItemOutcome::Output(text) = &reported[1] else {
            panic!("no output: {reported:?}");
        };
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "(50 earlier lines not kept)");
        assert_eq!(lines[1], "51");
        assert_eq!(lines.last(), Some(&"250"));
        assert_eq!(lines.len(), 201);
    }

    #[test]
    fn starts_in_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        let path = serde_json::to_string(folder.path()).unwrap();
        let (_, reported) = act(&shell("pwd", &format!(r#","workingFolder":{path}"#)), &StopFlag::new());
        let real = std::fs::canonicalize(folder.path()).unwrap();
        assert_eq!(reported[1], ItemOutcome::Output(real.display().to_string()));
    }

    #[test]
    fn a_program_gets_its_arguments() {
        let run = step(r#"{"type":"runCommand","shell":"program","command":"echo","arguments":"hello there"}"#);
        let (result, reported) = act(&run, &StopFlag::new());
        assert_eq!(result, Ok(()));
        assert_eq!(reported[1], ItemOutcome::Output("hello there".into()));
    }

    #[test]
    fn a_program_that_cannot_start_says_so() {
        let run = step(r#"{"type":"runCommand","shell":"program","command":"no-such-program-here"}"#);
        let (result, reported) = act(&run, &StopFlag::new());
        assert!(
            result
                .unwrap_err()
                .starts_with("no-such-program-here couldn't be started")
        );
        assert!(reported.is_empty());
    }

    #[test]
    fn stops_at_the_time_limit_with_what_it_started() {
        let settings: RunCommand = settings(&shell("echo started; sleep 30", "")).unwrap();
        let started = Instant::now();
        let ran = command::run(
            &settings,
            &settings.folder(),
            Duration::from_millis(300),
            &StopFlag::new(),
        )
        .unwrap();
        assert_eq!(ran.ended, Ended::TimedOut);
        assert_eq!(ran.output, ["started"]);
        // The sleep was stopped too, so the output closed at once.
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }

    #[test]
    fn stop_ends_it() {
        let stop = StopFlag::new();
        let later = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            later.stop();
        });
        let started = Instant::now();
        let (result, reported) = act(&shell("sleep 30", ""), &stop);
        assert_eq!(result, Ok(()));
        assert_eq!(
            reported[0],
            ItemOutcome::Skipped("Command Prompt: sleep 30 · Stopped before it finished.".into())
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_stopped_task_does_not_start_it() {
        let stop = StopFlag::new();
        stop.stop();
        let never_touch = NeverTouch::empty();
        let cx = WorkContext {
            stop: &stop,
            conditions: &[],
            never_touch: &never_touch,
            now: jiff::Timestamp::now(),
            apps: AppLists::none(),
            own_files: handyman_module::OwnFiles::default(),
            prompt: &Unseen,
        };
        let run = shell("echo should-not-run", "");
        let plan = Custom.plan(&run, &cx).unwrap();
        let mut reported = Vec::new();
        assert_eq!(
            Custom.act(&run, &plan.items, &cx, &mut |_, outcome| reported.push(outcome)),
            Ok(())
        );
        assert!(reported.is_empty());
    }
}

#[cfg(windows)]
mod running_on_windows {
    use super::*;

    fn powershell(command: &str) -> Step {
        let command = serde_json::to_string(command).unwrap();
        step(&format!(
            r#"{{"type":"runCommand","shell":"powerShell","command":{command}}}"#
        ))
    }

    fn output(reported: &[ItemOutcome]) -> &str {
        match reported.get(1) {
            Some(ItemOutcome::Output(text)) => text,
            _ => panic!("no output: {reported:?}"),
        }
    }

    #[test]
    fn command_prompt_keeps_both_streams_and_the_exit_code() {
        let (result, reported) = act(&shell("echo one& echo two 1>&2& exit /b 3", ""), &StopFlag::new());
        assert_eq!(result, Err("It ended with exit code 3.".into()));
        let mut lines: Vec<&str> = output(&reported).lines().map(str::trim).collect();
        lines.sort_unstable();
        assert_eq!(lines, ["one", "two"]);
    }

    #[test]
    fn powershell_gets_the_command_as_typed() {
        let (result, reported) = act(
            &powershell("$word = 'caf\u{e9}'\nWrite-Output 'say \"hi\" & go'\nWrite-Output $word"),
            &StopFlag::new(),
        );
        assert_eq!(result, Ok(()), "{reported:?}");
        assert_eq!(output(&reported), "say \"hi\" & go\ncaf\u{e9}");
    }

    #[test]
    fn powershell_errors_read_as_text() {
        let (result, reported) = act(&powershell("Write-Error 'went wrong'"), &StopFlag::new());
        assert!(result.is_err(), "{reported:?}");
        let text = output(&reported);
        assert!(text.contains("went wrong"), "{text}");
        assert!(!text.contains("CLIXML") && !text.contains("<Objs"), "{text}");
    }

    #[test]
    fn a_program_gets_its_arguments() {
        let run = step(
            r#"{"type":"runCommand","shell":"program","command":"%SystemRoot%\\System32\\cmd.exe","arguments":"/d /c echo hello there"}"#,
        );
        let (result, reported) = act(&run, &StopFlag::new());
        assert_eq!(result, Ok(()), "{reported:?}");
        assert_eq!(output(&reported).trim(), "hello there");
    }

    #[test]
    fn stops_at_the_time_limit() {
        let settings: RunCommand = settings(&shell("echo started& ping -n 30 127.0.0.1 >nul", "")).unwrap();
        let started = Instant::now();
        let ran = command::run(
            &settings,
            &settings.folder(),
            Duration::from_millis(1500),
            &StopFlag::new(),
        )
        .unwrap();
        assert_eq!(ran.ended, Ended::TimedOut);
        assert_eq!(ran.output, ["started"]);
        assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    }
}
