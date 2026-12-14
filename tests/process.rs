#![cfg(unix)]

use numlin_solver::{solve_cancellable, Board, Engine, Error, Options};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

struct WorkerFixture(PathBuf);

impl WorkerFixture {
    fn new(behavior: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "numlin-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let script = dir.join("worker");
        let header = r#"#!/bin/sh
IFS= read -r request
case "$request" in
  *'"engine":"dfs"'*) engine=dfs ;;
  *) engine=sat ;;
esac
echo "$$" > "$0.pid.$$"
echo "$$" > "$0.$engine"
"#;
        fs::write(&script, format!("{header}{behavior}\n")).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        Self(dir)
    }

    fn options(&self) -> Options {
        Options {
            threads: 2,
            worker_executable: Some(self.0.join("worker")),
            timeout: Some(Duration::from_secs(10)),
            ..Options::default()
        }
    }

    fn assert_reaped(&self) {
        for name in ["worker.dfs", "worker.sat"] {
            assert!(self.0.join(name).is_file());
        }
        let mut workers = 0;
        for entry in fs::read_dir(&self.0).unwrap() {
            let entry = entry.unwrap();
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with("worker.pid.")
            {
                continue;
            }
            workers += 1;
            let pid = fs::read_to_string(entry.path()).unwrap();
            let probe = Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(Stdio::null())
                .status()
                .unwrap();
            assert!(!probe.success(), "worker {pid} survived");
        }
        assert_eq!(workers, 2);
    }
}

impl Drop for WorkerFixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn cancellation_and_timeout_reap_both_workers() {
    let board = Board::parse("1.1").unwrap();
    // Closing stdout early must leave the parent free to enforce a deadline.
    let fixture = WorkerFixture::new("exec 1>&-\nexec sleep 30");
    let flag = AtomicBool::new(false);
    std::thread::scope(|s| {
        let solve = s.spawn(|| solve_cancellable(&board, &fixture.options(), &flag));
        let start = Instant::now();
        while !["worker.dfs", "worker.sat"]
            .iter()
            .all(|p| fixture.0.join(p).exists())
        {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        flag.store(true, Ordering::Relaxed);
        assert!(matches!(solve.join().unwrap(), Err(Error::Cancelled)));
    });
    fixture.assert_reaped();

    let fixture = WorkerFixture::new("exec sleep 30");
    let options = Options {
        timeout: Some(Duration::from_secs(1)),
        ..fixture.options()
    };
    assert!(matches!(
        solve_cancellable(&board, &options, &AtomicBool::new(false)),
        Err(Error::TimedOut)
    ));
    fixture.assert_reaped();
}

fn auto_accepts_the_first_success_and_reaps_the_other_worker() {
    let board = Board::parse("1.1").unwrap();
    for (winner, loser) in [(Engine::Sat, "dfs"), (Engine::Dfs, "sat")] {
        for action in ["exec sleep 30", "echo '{\"error\":\"failed\"}'; exit 2"] {
            let fixture = WorkerFixture::new(&format!(
                r#"
if [ "$engine" = "{loser}" ]; then {action}; fi
while [ ! -s "$0.{loser}" ]; do sleep 0.01; done
echo '{{"engine":"'$engine'","direction":0,"steps":0,"solutions":1,"canonical_solutions":1,"first_solution":[2,10,8],"elapsed_seconds":0,"cubes":1,"cubes_solved":1}}'
"#
            ));
            let result =
                solve_cancellable(&board, &fixture.options(), &AtomicBool::new(false)).unwrap();
            assert_eq!(result.engine, winner);
            fixture.assert_reaped();
        }
    }
}

#[test]
fn worker_lifecycle() {
    cancellation_and_timeout_reap_both_workers();
    auto_accepts_the_first_success_and_reaps_the_other_worker();
}

#[test]
fn cooperative_child_survives_a_failed_dfs_probe_race() {
    // Each lane has a unique horizontal route. Exercise the large-board
    // schedule with one SAT process and one failing DFS process.
    let rows: Vec<_> = (1..=15)
        .map(|id| format!("{id} {} {id}", ["."; 13].join(" ")))
        .collect();
    let board = Board::parse(&format!(
        "---------------\n{}\n---------------",
        rows.join("\n")
    ))
    .unwrap();
    let route: Vec<_> = (0..225)
        .map(|i| match i % 15 {
            0 => 2,
            14 => 8,
            _ => 10,
        })
        .collect();
    let reply = serde_json::json!({
        "engine": "sat", "direction": 0, "steps": 0, "solutions": 1,
        "canonical_solutions": 1, "first_solution": route, "elapsed_seconds": 0,
        "cubes": 1, "cubes_solved": 1
    });
    let fixture = WorkerFixture::new(&format!(
        r#"
case "$NUMLIN_WORKER_STRATEGY" in
  edges) echo '{{"error":"failed"}}'; exit 2 ;;
  coop)
    while [ ! -s "$0.dfs" ]; do sleep 0.01; done
    sleep 0.1
    echo '{reply}'
    ;;
  *) exit 2 ;;
esac
"#
    ));
    let options = Options {
        threads: 4,
        ..fixture.options()
    };
    let result = solve_cancellable(&board, &options, &AtomicBool::new(false)).unwrap();
    assert_eq!(result.engine, Engine::Sat);
    assert!(result.is_unique());
    fixture.assert_reaped();
}
