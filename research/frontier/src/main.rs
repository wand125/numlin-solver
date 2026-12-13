use numlin_frontier::{grid_edges, solve, Options, SolveError, Stats};
use numlin_native::transform::{transform_problem, TRANSFORM_NAMES};
use numlin_native::urls::decode_url;
use numlin_native::Problem;
use std::process::ExitCode;

const USAGE: &str = "Usage: numlin_frontier [--transform K] [--no-bracket] [--no-detour] [--full-cover] [--no-answer] [--max-states N] [--verbose] URL";

struct Args {
    options: Options,
    transform: Option<usize>,
    url: String,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = std::env::args().skip(1);
    let mut options = Options::default();
    let mut transform = None;
    let mut url = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--no-bracket" => options.bracket = false,
            "--no-detour" => options.no_detour = true,
            "--full-cover" => options.full_cover = true,
            "--no-answer" => options.answer = false,
            "--verbose" => options.verbose = true,
            "--transform" | "--max-states" => {
                let value = args
                    .next()
                    .ok_or_else(|| format!("missing value for {arg}"))?;
                let value = value
                    .parse::<usize>()
                    .map_err(|_| format!("invalid value for {arg}: {value}"))?;
                if arg == "--transform" {
                    if value >= 8 {
                        return Err("--transform must be in 0..8".into());
                    }
                    transform = Some(value);
                } else {
                    options.max_states = value;
                }
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option: {arg}")),
            _ => {
                if url.replace(arg).is_some() {
                    return Err("expected exactly one URL".into());
                }
            }
        }
    }
    Ok(Some(Args {
        options,
        transform,
        url: url.ok_or("missing URL")?,
    }))
}

fn print_stats(stats: &Stats) {
    println!("max layer states: {}", stats.max_layer_states);
    println!("total states: {}", stats.total_states);
    println!("elapsed: {:.6}", stats.elapsed.as_secs_f64());
}

fn print_answer(chosen: &[bool], problem: &Problem) {
    let h = problem.height();
    let w = problem.width();
    let mut horizontal = vec![false; h * w];
    let mut vertical = vec![false; h * w];
    for ((u, v), &line) in grid_edges(h, w).into_iter().zip(chosen) {
        // Use coordinates: on a one-column board a down edge also has v=u+1.
        if u / w == v / w {
            horizontal[u] = line;
        } else {
            vertical[u] = line;
        }
    }
    // Same layout as numlin_v2's answer printer.
    for y in 0..h {
        for x in 0..w {
            match problem[(y, x)] {
                Some(value) => print!("{}", clue_char(value)),
                None => print!("+"),
            }
            if x + 1 < w {
                print!("{}", if horizontal[y * w + x] { '─' } else { ' ' });
            }
        }
        println!();
        if y + 1 < h {
            for x in 0..w {
                print!("{}", if vertical[y * w + x] { '│' } else { ' ' });
                if x + 1 < w {
                    print!(" ");
                }
            }
            println!();
        }
    }
}

// Base-62 representation for clue values: 1..9, a..z, A..Z.
fn clue_char(value: i32) -> char {
    const DIGITS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    DIGITS
        .get(value as usize)
        .copied()
        .map(char::from)
        .unwrap_or_else(|| panic!("clue value cannot be represented by one character: {value}"))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut problem = decode_url(&args.url);
    if let Some(k) = args.transform {
        problem = transform_problem(&problem, k);
        println!(
            "transform: {k} ({}) — answer uses transformed orientation",
            TRANSFORM_NAMES[k]
        );
    }
    match solve(&problem, &args.options) {
        Ok(result) => {
            if result.count == u64::MAX {
                println!("solutions: >= 18446744073709551615 (saturated)");
            } else {
                println!("solutions: {}", result.count);
            }
            print_stats(&result.stats);
            if let Some(answer) = result.answer {
                print_answer(&answer, &problem);
            }
            if result.count > 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(error @ SolveError::MaxStates { .. }) => {
            println!("{error}");
            // An interrupted count is unknown, not zero or a complete count.
            println!("solutions: unknown (aborted)");
            if let SolveError::MaxStates { stats, .. } = error {
                print_stats(&stats);
            }
            ExitCode::from(3)
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}
