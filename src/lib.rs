//! Solve Numberlink puzzles, allowing unused cells and counting detours.
//!
//! ```
//! use numlin_solver::{solve, Board, Options, Selection};
//!
//! let board = Board::parse("1..1\n2..2")?;
//! let options = Options { engine: Selection::Dfs, threads: 1, ..Options::default() };
//! let answer = solve(&board, &options)?;
//! assert!(answer.is_unique());
//! assert_eq!(answer.first_solution.as_deref(), Some(&[2, 10, 10, 8, 2, 10, 10, 8][..]));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod detour;
mod input;
mod links;
mod process;
pub mod worker;

pub use input::Board;
pub use worker::{solve_request, Engine, Request, Selection, Solution, DEFAULT_RACE_BUDGET};

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Options {
    pub engine: Selection,
    /// Search threads (1..=256). Auto uses one whole-board SAT search at one thread.
    pub threads: usize,
    /// DFS direction race budget per candidate, in search steps. Auto uses
    /// shorter probes when this is set to DEFAULT_RACE_BUDGET.
    pub race_budget: u64,
    /// Wall-clock limit for a worker run, including startup.
    pub timeout: Option<Duration>,
    /// Path to a numlin-solver executable implementing the --worker protocol.
    pub worker_executable: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            engine: Selection::Auto,
            threads: std::thread::available_parallelism()
                .map_or(1, usize::from)
                .min(256),
            race_budget: DEFAULT_RACE_BUDGET,
            timeout: None,
            worker_executable: None,
        }
    }
}

#[derive(Debug)]
pub enum Error {
    InvalidBoard(String),
    InvalidOptions(String),
    Worker(String),
    Cancelled,
    TimedOut,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBoard(msg) | Self::InvalidOptions(msg) | Self::Worker(msg) => {
                f.write_str(msg)
            }
            Self::Cancelled => f.write_str("solve cancelled"),
            Self::TimedOut => f.write_str("solve timed out"),
        }
    }
}

impl std::error::Error for Error {}

fn validate(board: &Board, options: &Options) -> Result<(), Error> {
    worker::check_options(options.threads, options.race_budget).map_err(Error::InvalidOptions)?;
    board.validate().map_err(Error::InvalidBoard)
}

/// DFS and cube SAT without a deadline run in the calling process.
/// Auto, Flow and time-limited searches use child processes so the remaining
/// work can be stopped.
pub fn solve(board: &Board, options: &Options) -> Result<Solution, Error> {
    let engine = match (options.engine, options.timeout) {
        (Selection::Dfs, None) => Engine::Dfs,
        (Selection::Sat, None) => Engine::Sat,
        _ => return solve_cancellable(board, options, &AtomicBool::new(false)),
    };
    validate(board, options)?;
    worker::solve_board(board, engine, options.threads, options.race_budget).map_err(Error::Worker)
}

/// Run in child processes. Setting `cancelled` to true kills and reaps the
/// workers before this function returns `Error::Cancelled`.
///
/// Set `Options::worker_executable` to select a specific binary. By default
/// the library looks beside the calling executable, then on PATH.
pub fn solve_cancellable(
    board: &Board,
    options: &Options,
    cancelled: &AtomicBool,
) -> Result<Solution, Error> {
    validate(board, options)?;
    let executable = options.worker_executable.clone().unwrap_or_else(|| {
        let name = format!("numlin-solver{}", std::env::consts::EXE_SUFFIX);
        std::env::current_exe()
            .ok()
            .map(|p| p.with_file_name(&name))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from(name))
    });
    process::solve(board, options, &executable, cancelled)
}
