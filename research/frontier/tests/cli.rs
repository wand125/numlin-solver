use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_numlin_frontier"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn counts_formats_and_transforms() {
    let output = run(&["https://puzz.link/p?numlin/2/1/11"]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(text.starts_with("solutions: 1\n"));
    assert!(text.contains("max layer states: 1\ntotal states: 2\nelapsed: "));
    assert!(text.ends_with("1─1\n"));

    let output = run(&["--transform", "1", "https://puzz.link/p?numlin/2/1/11"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("answer uses transformed orientation"));
    assert!(stdout(&output).ends_with("1\n│\n1\n"));

    let output = run(&[
        "--no-answer",
        "--no-bracket",
        "https://puzz.link/p?numlin/3/3/1m1",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).starts_with("solutions: 12\n"));
    assert_eq!(stdout(&output).lines().count(), 4);
}

#[test]
fn unsatisfiable_and_aborted_exit_codes() {
    let output = run(&["https://puzz.link/p?numlin/4/1/1212"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).starts_with("solutions: 0\n"));

    let output = run(&["--max-states", "1", "https://puzz.link/p?numlin/3/3/1m1"]);
    assert_eq!(output.status.code(), Some(3));
    let text = stdout(&output);
    assert!(text.starts_with("ABORT: layer 1 has 2 states\n"));
    assert!(text.contains("solutions: unknown (aborted)\n"));
    assert!(text.contains("max layer states: 2\n"));
    assert!(text.contains("total states: 3\n"));
    assert!(text.contains("elapsed: "));
}

#[test]
fn no_detour_filters_raw_count() {
    let url = "https://puzz.link/p?numlin/2/2/11h";
    let raw = run(&["--no-answer", url]);
    assert_eq!(raw.status.code(), Some(0));
    assert!(stdout(&raw).starts_with("solutions: 2\n"));
    for extra in [vec!["--no-detour"], vec!["--no-detour", "--no-bracket"]] {
        let mut args = vec!["--no-answer", url];
        args.extend(extra);
        let filtered = run(&args);
        assert_eq!(filtered.status.code(), Some(0));
        assert!(stdout(&filtered).starts_with("solutions: 1\n"));
        assert_eq!(stdout(&filtered).lines().count(), 4);
    }
    assert!(stdout(&run(&["--help"])).contains("--no-detour"));
}

#[test]
fn verbose_progress_and_invalid_arguments() {
    let output = run(&[
        "--verbose",
        "--no-answer",
        "https://puzz.link/p?numlin/6/3/x",
    ]);
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("layer 25:"));
    assert!(stderr.contains("max layer states:"));
    for args in [
        vec!["--transform", "8", "url"],
        vec!["--max-states"],
        vec!["--bad"],
        vec![],
    ] {
        assert_eq!(run(&args).status.code(), Some(2));
    }
}
