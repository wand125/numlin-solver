use crate::worker::{Reply, MAX_PROTOCOL_BYTES};
use crate::{Board, Engine, Error, Options, Request, Selection, Solution};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

type Completion = (usize, Result<Solution, String>);

struct Job {
    child: Arc<Mutex<Child>>,
    reader: Option<JoinHandle<()>>,
}

fn kill_and_wait(child: &mut Child) -> io::Result<ExitStatus> {
    if child.try_wait()?.is_none() {
        if let Err(error) = child.kill() {
            // The worker may have exited between try_wait and kill.
            if child.try_wait()?.is_none() {
                return Err(error);
            }
        }
    }
    child.wait()
}

impl Job {
    fn start(
        executable: &Path,
        request: &Request,
        id: usize,
        strategy: &str,
        board: Arc<Board>,
        sender: mpsc::Sender<Completion>,
    ) -> Result<Self, String> {
        let mut message = serde_json::to_vec(request).map_err(|e| e.to_string())?;
        message.push(b'\n');
        if message.len() as u64 > MAX_PROTOCOL_BYTES {
            return Err("request exceeds 1 MiB".into());
        }
        let mut command = Command::new(executable);
        command
            .arg("--worker")
            .env(crate::worker::STRATEGY, strategy)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // The foreground CLI handles Ctrl-C and reaps the workers itself.
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let child = command.spawn().map_err(|e| {
            format!(
                "could not start Numberlink worker {}: {e}",
                executable.display()
            )
        })?;
        // Establish the cleanup guard before any fallible pipe operations.
        let mut job = Job {
            child: Arc::new(Mutex::new(child)),
            reader: None,
        };
        let (mut stdin, stdout) = {
            let mut child = job.child.lock().unwrap();
            (child.stdin.take().unwrap(), child.stdout.take().unwrap())
        };
        let child = Arc::clone(&job.child);
        let engine = request.engine;
        job.reader = Some(
            thread::Builder::new()
                .name(format!("{} result", engine.name()))
                .spawn(move || {
                    let written = stdin.write_all(&message).map_err(|e| e.to_string());
                    drop(stdin);
                    let result = written.and_then(|()| read_result(stdout, &child, &board, engine));
                    let _ = sender.send((id, result));
                })
                .map_err(|e| e.to_string())?,
        );
        Ok(job)
    }

    fn stop(&mut self) -> io::Result<()> {
        kill_and_wait(&mut self.child.lock().unwrap())?;
        if let Some(reader) = self.reader.take() {
            reader
                .join()
                .map_err(|_| io::Error::other("worker reader panicked"))?;
        }
        Ok(())
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn read_result(
    stdout: ChildStdout,
    child: &Mutex<Child>,
    board: &Board,
    engine: Engine,
) -> Result<Solution, String> {
    let mut output = Vec::new();
    stdout
        .take(MAX_PROTOCOL_BYTES + 1)
        .read_to_end(&mut output)
        .map_err(|e| e.to_string())?;
    if output.len() as u64 > MAX_PROTOCOL_BYTES {
        return Err("worker reply exceeds 1 MiB".into());
    }
    // Keep the child lock available to Stop even if stdout closes before exit.
    let status = loop {
        if let Some(status) = child
            .lock()
            .unwrap()
            .try_wait()
            .map_err(|e| e.to_string())?
        {
            break status;
        }
        thread::sleep(Duration::from_millis(2));
    };
    match serde_json::from_slice(&output).map_err(|e| format!("worker exited ({status}): {e}"))? {
        Reply::Error { error } => Err(error),
        Reply::Solved(solution) if status.success() && solution.engine == engine => {
            validate_solution(board, &solution)?;
            Ok(solution)
        }
        Reply::Solved(_) => Err(format!("unexpected worker result ({status})")),
    }
}

fn validate_solution(board: &Board, solution: &Solution) -> Result<(), String> {
    let counts_match = if solution.detour.is_some() {
        solution.solutions == 2 && solution.canonical_solutions == Some(1)
    } else {
        solution
            .canonical_solutions
            .is_none_or(|n| n == solution.solutions)
    };
    if solution.direction > 7
        || !solution.elapsed_seconds.is_finite()
        || solution.elapsed_seconds < 0.0
        || (solution.solutions == 0) != solution.first_solution.is_none()
        || !counts_match
        || (solution.engine == Engine::Sat
            && (solution.solutions > 2
                || solution.cubes.is_none()
                || solution.cubes_solved.is_none()))
    {
        return Err("invalid worker result".into());
    }
    if let Some(links) = &solution.first_solution {
        let pairs = board.pair_ids(links)?;
        if let Some(route) = &solution.detour {
            if !crate::detour::is_valid_detour(board.width(), board.height(), links, &pairs, route)
            {
                return Err("invalid worker detour".into());
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DfsPace {
    Stalled,
    Typical,
    Fast,
}

const FAST_PROGRESS: f64 = 1e-4;
const LOW_PROGRESS: f64 = 1e-5;

fn classify(mut advance: impl FnMut(usize) -> Result<f64, Error>) -> Result<DfsPace, Error> {
    let mut progress = advance(10_000)?;
    // Some initially slow scans recover by 100k steps. Extend only these
    // uncertain starts, retaining the original DFS state in each direction.
    if (1e-7..LOW_PROGRESS).contains(&progress) {
        progress = advance(90_000)?;
    }
    Ok(if progress >= FAST_PROGRESS {
        DfsPace::Fast
    } else if progress < LOW_PROGRESS {
        DfsPace::Stalled
    } else {
        DfsPace::Typical
    })
}

// The estimates only guide scheduling. Each child proves its own result.
fn probe(board: &Board, check: impl Fn() -> Result<Duration, Error>) -> Result<DfsPace, Error> {
    let mut starts = Vec::with_capacity(4);
    for direction in board.puzzle.edge_directions() {
        check()?;
        starts.push(rowscan_dfs::BrowserSearch::new(
            board.puzzle.clone(),
            direction,
            rowscan_dfs::Options {
                memo_bits: 0,
                ..Default::default()
            },
        ));
    }
    classify(|steps| {
        let mut best = 0.0_f64;
        for search in &mut starts {
            for _ in 0..steps / 1_000 {
                check()?;
                search.run_budget(1_000, 2);
                let state = search.report().1;
                if state.finished {
                    return Ok(1.0);
                }
                best = best.max(state.progress);
                if best >= FAST_PROGRESS {
                    return Ok(best);
                }
            }
        }
        Ok(best)
    })
}

fn schedule(
    selection: Selection,
    threads: usize,
    area: usize,
    pace: DfsPace,
) -> Vec<(Engine, usize, &'static str)> {
    match selection {
        Selection::Dfs => return vec![(Engine::Dfs, threads, "")],
        Selection::Sat => return vec![(Engine::Sat, threads, "")],
        Selection::Flow => return vec![(Engine::Sat, threads, "coop")],
        Selection::Auto => {}
    }
    let sat = if threads <= 2 || area < 225 {
        1
    } else {
        match pace {
            DfsPace::Stalled => threads - 1,
            DfsPace::Typical => threads / 2,
            DfsPace::Fast => (threads / 4).max(1),
        }
    };
    let mut jobs = vec![(Engine::Sat, sat, if area < 225 { "whole" } else { "coop" })];
    if threads > sat {
        let directions = if pace == DfsPace::Stalled {
            "wide"
        } else {
            "edges"
        };
        jobs.push((Engine::Dfs, threads - sat, directions));
    }
    jobs
}

pub(crate) fn solve(
    board: &Board,
    options: &Options,
    executable: &Path,
    cancelled: &AtomicBool,
) -> Result<Solution, Error> {
    let started = Instant::now();
    let remaining = || {
        if cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let poll = Duration::from_millis(5);
        match options.timeout {
            Some(t) if started.elapsed() >= t => Err(Error::TimedOut),
            Some(t) => Ok(poll.min(t.saturating_sub(started.elapsed()))),
            None => Ok(poll),
        }
    };
    let area = board.width() * board.height();
    let pace = if options.engine == Selection::Auto
        && options.threads > 1
        && area >= 225
        && options.race_budget == crate::DEFAULT_RACE_BUDGET
    {
        probe(board, remaining)?
    } else {
        DfsPace::Typical
    };
    let engines = schedule(options.engine, options.threads, area, pace);
    let board = Arc::new(board.clone());
    let (sender, receiver) = mpsc::channel();
    let mut jobs = Vec::new();
    let mut failures = Vec::new();
    let text = board.to_url();
    for (id, (engine, threads, strategy)) in engines.iter().copied().enumerate() {
        remaining()?;
        let request = Request {
            engine,
            puzzle_text: text.clone(),
            threads,
            race_budget: options.race_budget,
        };
        match Job::start(
            executable,
            &request,
            id,
            strategy,
            Arc::clone(&board),
            sender.clone(),
        ) {
            Ok(job) => jobs.push((id, job)),
            Err(e) => failures.push(format!("{}: {e}", engine.name())),
        }
    }
    drop(sender);
    while !jobs.is_empty() {
        let (id, result) = match receiver.recv_timeout(remaining()?) {
            Ok(done) => done,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Error::Worker("worker result channel closed".into()));
            }
        };
        match result {
            Ok(solution) => {
                for (_, job) in &mut jobs {
                    job.stop().map_err(|e| Error::Worker(e.to_string()))?;
                }
                return Ok(solution);
            }
            Err(e) => {
                let engine = engines[id].0;
                failures.push(format!("{}: {e}", engine.name()));
                jobs.retain(|(active, _)| *active != id);
            }
        }
    }
    Err(Error::Worker(failures.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_observes_cancellation_before_searching() {
        let board = Board::parse("1..1").unwrap();
        assert!(matches!(
            probe(&board, || Err(Error::Cancelled)),
            Err(Error::Cancelled)
        ));
        assert_eq!(probe(&board, || Ok(Duration::ZERO)).unwrap(), DfsPace::Fast);
    }

    #[test]
    fn only_uncertain_starts_need_a_second_probe() {
        use DfsPace::*;
        for (start, after, pace) in [
            (0.0, None, Stalled),
            (1e-7, Some(1e-6), Stalled),
            (1e-6, Some(1e-5), Typical),
            (1e-6, Some(1e-4), Fast),
            (1e-5, None, Typical),
            (1e-4, None, Fast),
        ] {
            let mut calls = vec![];
            let result = classify(|steps| {
                calls.push(steps);
                Ok(if steps == 10_000 {
                    start
                } else {
                    after.unwrap()
                })
            });
            assert_eq!(result.unwrap(), pace);
            assert_eq!(calls[0], 10_000);
            assert_eq!(calls.get(1).copied(), after.map(|_| 90_000));
        }
    }

    #[test]
    fn auto_reserves_a_search_for_each_engine_when_possible() {
        use DfsPace::*;
        let auto = |n, area, pace| schedule(Selection::Auto, n, area, pace);
        assert_eq!(auto(1, 225, Typical), [(Engine::Sat, 1, "coop")]);
        assert_eq!(
            auto(2, 225, Stalled),
            [(Engine::Sat, 1, "coop"), (Engine::Dfs, 1, "wide")]
        );
        assert_eq!(
            auto(8, 224, Typical),
            [(Engine::Sat, 1, "whole"), (Engine::Dfs, 7, "edges")]
        );
        for (pace, k, dirs) in [
            (Fast, 2, "edges"),
            (Typical, 4, "edges"),
            (Stalled, 7, "wide"),
        ] {
            assert_eq!(
                auto(8, 225, pace),
                [(Engine::Sat, k, "coop"), (Engine::Dfs, 8 - k, dirs)]
            );
        }
    }

    #[test]
    fn search_budget_is_never_oversubscribed() {
        for selection in [
            Selection::Auto,
            Selection::Dfs,
            Selection::Sat,
            Selection::Flow,
        ] {
            for (area, pace) in [
                (1, DfsPace::Typical),
                (224, DfsPace::Typical),
                (225, DfsPace::Typical),
                (225, DfsPace::Fast),
                (1024, DfsPace::Stalled),
            ] {
                for n in 1..=256 {
                    let jobs = schedule(selection, n, area, pace);
                    assert!(jobs.iter().all(|job| job.1 > 0));
                    let used: usize = jobs.iter().map(|job| job.1).sum();
                    assert_eq!(used, n);
                    if selection == Selection::Flow {
                        assert_eq!(jobs, [(Engine::Sat, n, "coop")]);
                    }
                    if selection == Selection::Auto {
                        assert_eq!(
                            jobs.iter().filter(|j| j.0 == Engine::Dfs).count(),
                            usize::from(n > 1)
                        );
                        assert_eq!(jobs.iter().filter(|j| j.0 == Engine::Sat).count(), 1);
                        if n <= 2 || area < 225 {
                            assert_eq!(jobs[0].1, 1);
                        }
                    }
                }
            }
        }
    }
}
