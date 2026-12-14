use std::io::Write;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_numlin-solver");

fn cli(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

fn success(args: &[&str]) -> String {
    let output = cli(args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn solve_convert_and_worker_protocol() {
    let file = "bench/smoke.txt";
    let url = success(&["convert", file, "--to", "url"]);
    let url = url.trim_end();
    assert_eq!(
        success(&["convert", url, "--to", "text"]),
        include_str!("../bench/smoke.txt")
    );
    for engine in ["dfs", "sat", "auto", "flow"] {
        let reply = success(&[
            "solve",
            url,
            "--engine",
            engine,
            "--threads",
            "2",
            "--answer",
            "--json",
            "--timeout",
            "10",
        ]);
        let value: serde_json::Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(value["solutions"], 2);
        assert_eq!(value["unique"], false);
        assert_eq!(value["canonical_solutions"], 1);
        assert_eq!(value["first_solution"].as_array().unwrap().len(), 20);
        assert_eq!(value["detour"], serde_json::json!([13, 18, 19, 14]));
        assert!(matches!(value["engine"].as_str(), Some("dfs" | "sat")));
        if engine == "flow" {
            assert_eq!(value["engine"], "sat");
        } else if engine != "auto" {
            assert_eq!(value["engine"], engine);
        }
        assert!(value["elapsed_seconds"].as_f64().unwrap() >= 0.0);
    }
    let diagram = success(&[
        "solve",
        file,
        "--engine",
        "dfs",
        "--threads",
        "1",
        "--answer",
    ]);
    assert!(diagram.contains("1 ─ ─ ─ 1"));
    let none = success(&[
        "solve",
        "p?numlin/3/2/1g22g1",
        "--engine",
        "sat",
        "--threads",
        "1",
        "--json",
    ]);
    let value: serde_json::Value = serde_json::from_str(&none).unwrap();
    assert_eq!(value["solutions"], 0);
    assert_eq!(value["unique"], false);
    assert!(value.get("first_solution").is_none());
    assert_eq!(
        cli(&["solve", file, "--threads", "2", "--timeout", "0"])
            .status
            .code(),
        Some(124)
    );
    for invalid in [
        ["--threads", "0"],
        ["--threads", "257"],
        ["--timeout", "NaN"],
        ["--engine", "unknown"],
    ] {
        assert_eq!(
            cli(&["solve", file, invalid[0], invalid[1]]).status.code(),
            Some(2)
        );
    }
    // A newline completes a request even when the client keeps stdin open.
    let mut child = Command::new(BIN)
        .arg("--worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{{}}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(error["error"].is_string());
}
