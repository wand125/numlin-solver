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

// Each SAT child has its own complete model and private learned clauses.
// Leave the rest of the search budget to a single work-stealing DFS pool.
fn schedule(
    selection: Selection,
    threads: usize,
    area: usize,
) -> Vec<(Engine, usize, &'static str)> {
    match selection {
        Selection::Dfs => return vec![(Engine::Dfs, threads, "")],
        Selection::Sat => return vec![(Engine::Sat, threads, "")],
        Selection::Flow => {
            return ["whole", "diagonal", "left", "ids", "right"]
                .into_iter()
                .take(threads)
                .map(|strategy| (Engine::Sat, 1, strategy))
                .collect();
        }
        Selection::Auto => {}
    }
    let mut jobs = vec![(Engine::Sat, 1, "whole")];
    if area >= 225 {
        for (minimum, strategy) in [(4, "diagonal"), (6, "left"), (12, "ids")] {
            if threads >= minimum {
                jobs.push((Engine::Sat, 1, strategy));
            }
        }
    }
    if threads > jobs.len() {
        jobs.push((Engine::Dfs, threads - jobs.len(), "edges"));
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
    let engines = schedule(
        options.engine,
        options.threads,
        board.width() * board.height(),
    );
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
    fn search_budget_is_never_oversubscribed() {
        for selection in [
            Selection::Auto,
            Selection::Dfs,
            Selection::Sat,
            Selection::Flow,
        ] {
            for area in [1, 224, 225, 1024] {
                for n in 1..=256 {
                    let jobs = schedule(selection, n, area);
                    assert!(jobs.iter().all(|job| job.1 > 0));
                    let used: usize = jobs.iter().map(|job| job.1).sum();
                    if selection == Selection::Flow {
                        assert_eq!(used, n.min(5));
                        assert!(jobs.iter().all(|j| j.0 == Engine::Sat && j.1 == 1));
                    } else {
                        assert_eq!(used, n);
                    }
                    if selection == Selection::Auto {
                        assert_eq!(
                            jobs.iter().filter(|j| j.0 == Engine::Dfs).count(),
                            usize::from(n > 1)
                        );
                        assert!(jobs.iter().filter(|j| j.0 == Engine::Sat).all(|j| j.1 == 1));
                    }
                }
            }
        }
    }
}
