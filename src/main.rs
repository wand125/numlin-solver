use clap::{Parser, Subcommand, ValueEnum};
use numlin_solver::{solve_cancellable, worker, Board, Error, Options, Selection, Solution};
use serde_json::json;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "numlin-solver",
    version,
    about = "Solve and convert Numberlink puzzles"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Count solutions and test uniqueness, including detours.
    Solve {
        #[arg(value_name = "FILE|URL")]
        input: PathBuf,
        /// Select the automatic schedule or a single engine.
        #[arg(long, value_enum, default_value_t = Selection::Auto)]
        engine: Selection,
        /// Search threads (1..=256, default: available parallelism).
        #[arg(long, value_name = "N")]
        threads: Option<usize>,
        /// Include the first solution's lines or JSON edge masks.
        #[arg(long)]
        answer: bool,
        /// Write one JSON object.
        #[arg(long)]
        json: bool,
        /// Wall-clock time limit in seconds, including worker startup.
        #[arg(long, value_name = "SECS", value_parser = parse_seconds)]
        timeout: Option<Duration>,
    },
    /// Convert a puzzle to a puzz.link URL or framed text.
    Convert {
        #[arg(value_name = "FILE|URL")]
        input: PathBuf,
        #[arg(long, value_enum)]
        to: Format,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Url,
    Text,
}

fn parse_seconds(value: &str) -> Result<Duration, String> {
    let seconds: f64 = value.parse().map_err(|_| "expected seconds")?;
    Duration::try_from_secs_f64(seconds)
        .map_err(|_| "expected a finite nonnegative duration".into())
}

fn read_board(input: &Path) -> Result<Board, Error> {
    if let Some(url) = input
        .to_str()
        .filter(|s| s.starts_with("https://puzz.link/p?numlin/") || s.starts_with("p?numlin/"))
    {
        return Board::parse(url).map_err(Error::InvalidBoard);
    }
    let text = std::fs::read_to_string(input)
        .map_err(|e| Error::InvalidBoard(format!("{}: {e}", input.display())))?;
    Board::parse(&text).map_err(Error::InvalidBoard)
}

fn print_solution(
    board: &Board,
    solution: &Solution,
    answer: bool,
    as_json: bool,
) -> Result<(), Error> {
    let count = solution.solutions.min(2);
    if as_json {
        let mut value = json!({
            "solutions": count,
            "unique": solution.is_unique(),
            "canonical_solutions": solution.canonical_solutions,
            "engine": solution.engine,
            "elapsed_seconds": solution.elapsed_seconds,
        });
        if answer {
            value["first_solution"] = json!(solution.first_solution);
            value["detour"] = json!(solution.detour);
        }
        println!("{value}");
    } else {
        let count = ["0", "1", "multiple (2+)"][count as usize];
        println!("solutions: {count}");
        println!("unique: {}", solution.is_unique());
        println!("engine: {}", solution.engine.name());
        println!("elapsed_seconds: {:.6}", solution.elapsed_seconds);
        if let (true, Some(links)) = (answer, &solution.first_solution) {
            println!("{}", board.answer_text(links).map_err(Error::Worker)?);
        }
    }
    Ok(())
}

fn run(command: Command) -> Result<(), Error> {
    match command {
        Command::Convert { input, to } => {
            let board = read_board(&input)?;
            println!(
                "{}",
                match to {
                    Format::Url => board.to_url(),
                    Format::Text => board.to_text(),
                }
            );
        }
        Command::Solve {
            input,
            engine,
            threads,
            timeout,
            answer,
            json,
        } => {
            let board = read_board(&input)?;
            let defaults = Options::default();
            let options = Options {
                engine,
                threads: threads.unwrap_or(defaults.threads),
                timeout,
                worker_executable: Some(
                    std::env::current_exe().map_err(|e| Error::Worker(e.to_string()))?,
                ),
                ..defaults
            };
            let cancelled = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&cancelled);
            ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed))
                .map_err(|e| Error::Worker(e.to_string()))?;
            let solution = solve_cancellable(&board, &options, &cancelled)?;
            print_solution(&board, &solution, answer, json)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    if std::env::args_os().skip(1).eq(["--worker"]) {
        return match worker::run(io::stdin().lock(), io::stdout().lock()) {
            Ok(true) => ExitCode::SUCCESS,
            _ => ExitCode::from(2),
        };
    }
    match run(Cli::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(match e {
                Error::Cancelled => 130,
                Error::TimedOut => 124,
                _ => 2,
            })
        }
    }
}
