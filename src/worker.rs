use crate::input::Board;
use rowscan_dfs::{solve_race, solve_race_query, Options, SolutionQuery, RACE_EDGES};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};
use std::time::Instant;

pub const DEFAULT_RACE_BUDGET: u64 = 10_000_000;
pub const MAX_PROTOCOL_BYTES: u64 = 1_048_576;

// A hint for children of the automatic scheduler. The public Request wire
// format stays unchanged, so an older worker can still solve either request.
pub(crate) const STRATEGY: &str = "NUMLIN_WORKER_STRATEGY";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Dfs,
    Sat,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dfs => "DFS",
            Self::Sat => "SAT",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Selection {
    #[default]
    Auto,
    Dfs,
    Sat,
    /// Run one cooperative flow SAT search with all threads.
    Flow,
}

impl Selection {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Dfs => "dfs",
            Self::Sat => "sat",
            Self::Flow => "flow",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub engine: Engine,
    pub puzzle_text: String,
    pub threads: usize,
    pub race_budget: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Solution {
    pub engine: Engine,
    pub cubes: Option<usize>,
    pub cubes_solved: Option<usize>,
    pub direction: u8,
    pub steps: u64,
    pub solutions: u64,
    /// Older workers only reported their canonical count in `solutions`.
    #[serde(default)]
    pub canonical_solutions: Option<u64>,
    pub first_solution: Option<Vec<u8>>,
    #[serde(default)]
    pub detour: Option<Vec<usize>>,
    pub elapsed_seconds: f64,
}

impl Solution {
    /// Uniqueness under the puzzle rules, including paths through unused cells.
    pub fn is_unique(&self) -> bool {
        self.solutions == 1
    }

    fn from_canonical(
        engine: Engine,
        board: &Board,
        count: u64,
        first_solution: Option<Vec<u8>>,
        started: Instant,
    ) -> Self {
        let detour = match (count, first_solution.as_deref()) {
            (1, Some(links)) => {
                crate::detour::find_detour(board.puzzle.width, board.puzzle.height, links)
            }
            _ => None,
        };
        Self {
            engine,
            cubes: None,
            cubes_solved: None,
            direction: 0,
            steps: 0,
            solutions: if detour.is_some() { 2 } else { count },
            canonical_solutions: Some(count),
            first_solution,
            detour,
            elapsed_seconds: started.elapsed().as_secs_f64(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Reply {
    Solved(Solution),
    Error { error: String },
}

pub fn solve_request(request: &Request) -> Result<Solution, String> {
    run_request(request, "")
}

fn run_request(request: &Request, strategy: &str) -> Result<Solution, String> {
    check_options(request.threads, request.race_budget)?;
    let board = Board::parse(&request.puzzle_text)?;
    match (request.engine, strategy) {
        (Engine::Dfs, "edges") => return decide_dfs(&board, request, RACE_EDGES),
        (Engine::Dfs, "wide") => return decide_dfs(&board, request, 0),
        #[cfg(not(target_family = "wasm"))]
        (Engine::Sat, "coop") => return solve_cooperative(&board, request.threads),
        (Engine::Sat, "whole") => return solve_whole(&board, "auto", true),
        // Keep accepting projection hints from older callers.
        (Engine::Sat, "diagonal") => return solve_whole(&board, "diagonal", true),
        (Engine::Sat, "left") => return solve_whole(&board, "left", true),
        (Engine::Sat, "right") => return solve_whole(&board, "right", true),
        (Engine::Sat, "ids") => return solve_whole(&board, "auto", false),
        _ => {}
    }
    solve_board(&board, request.engine, request.threads, request.race_budget)
}

pub(crate) fn check_options(threads: usize, race_budget: u64) -> Result<(), String> {
    if !(1..=256).contains(&threads) {
        return Err("threads must be in 1..=256".into());
    }
    if race_budget == 0 {
        return Err("race_budget must be positive".into());
    }
    Ok(())
}

pub(crate) fn solve_board(
    board: &Board,
    engine: Engine,
    threads: usize,
    race_budget: u64,
) -> Result<Solution, String> {
    let started = Instant::now();
    if engine == Engine::Sat {
        return solve_sat(threads, board, started);
    }
    let options = Options {
        threads,
        memo_bits: 0,
        ..Options::default()
    };
    let raced = solve_race(&board.puzzle, race_budget, &options);
    dfs_solution(board, raced.outcome, started)
}

fn decide_dfs(
    board: &Board,
    request: &Request,
    race_candidates: usize,
) -> Result<Solution, String> {
    let started = Instant::now();
    let options = Options {
        threads: request.threads,
        // Never discard a branch based on a fingerprint alone.
        memo_bits: 0,
        race_candidates,
        ..Options::default()
    };
    let query = SolutionQuery {
        max_solutions: Some(2),
        ..SolutionQuery::default()
    };
    let budget = if request.race_budget == DEFAULT_RACE_BUDGET {
        100_000
    } else {
        request.race_budget
    };
    let raced = solve_race_query(&board.puzzle, budget, &options, &query)?;
    dfs_solution(board, raced.outcome, started)
}

fn dfs_solution(
    board: &Board,
    outcome: rowscan_dfs::Outcome,
    started: Instant,
) -> Result<Solution, String> {
    Ok(Solution {
        direction: outcome.direction,
        steps: outcome.steps,
        ..Solution::from_canonical(
            Engine::Dfs,
            board,
            outcome.solutions,
            outcome.first_solution,
            started,
        )
    })
}

#[cfg(not(target_family = "wasm"))]
fn solve_cooperative(board: &Board, threads: usize) -> Result<Solution, String> {
    let started = Instant::now();
    let result = cspuz_solver_backend::numlin_coop::run(
        [
            "--quiet".into(),
            "--threads".into(),
            threads.to_string(),
            "--max".into(),
            "2".into(),
            "--mode".into(),
            "adaptive".into(),
            "--share".into(),
            if threads == 1 { "none" } else { "all" }.into(),
            sat_url(board),
        ]
        .into_iter(),
    );
    sat_solution(board, result, started)
}

fn solve_whole(board: &Board, projection: &str, edges_only: bool) -> Result<Solution, String> {
    let started = Instant::now();
    let args = [
        "--quiet",
        "--threads",
        "1",
        "--max",
        "2",
        "--flow",
        projection,
        "--root",
        "--no-steal",
        "--balance",
        "0",
        "--cubes",
        "1",
    ];
    let result = cspuz_solver_backend::numlin_cube::run(
        args.into_iter()
            .chain(edges_only.then_some("--edges-only"))
            .map(String::from)
            .chain([sat_url(board)]),
    );
    sat_solution(board, result, started)
}

fn sat_url(board: &Board) -> String {
    crate::input::encode_url(
        board.puzzle.width,
        board.puzzle.height,
        board.puzzle.cells.iter().copied(),
    )
}

fn solve_sat(threads: usize, board: &Board, started: Instant) -> Result<Solution, String> {
    let result = cspuz_solver_backend::numlin_cube::run(
        [
            "--quiet".into(),
            "--threads".into(),
            threads.to_string(),
            "--max".into(),
            "2".into(),
            // Split expensive cubes using the same estimates as the desktop worker.
            "--balance-verify".into(),
            "10".into(),
            "--verify-floor".into(),
            "1e6".into(),
            sat_url(board),
        ]
        .into_iter(),
    );
    sat_solution(board, result, started)
}

fn sat_solution(
    board: &Board,
    result: cspuz_solver_backend::numlin_cube::DriverResult,
    started: Instant,
) -> Result<Solution, String> {
    if result.code != 0 && result.code != 1 {
        return Err(format!("SAT driver exited with code {}", result.code));
    }
    let first_solution = result.first.map(|edges| {
        let (w, h) = (board.puzzle.width, board.puzzle.height);
        // The driver returns edges of the dual grid: horizontal is H × (W-1).
        let mut links = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w.saturating_sub(1) {
                if edges.horizontal[y][x] {
                    links[y * w + x] |= 2;
                    links[y * w + x + 1] |= 8;
                }
            }
        }
        for y in 0..h.saturating_sub(1) {
            for x in 0..w {
                if edges.vertical[y][x] {
                    links[y * w + x] |= 4;
                    links[(y + 1) * w + x] |= 1;
                }
            }
        }
        links
    });
    if let Some(links) = &first_solution {
        crate::links::pair_ids(&board.puzzle, links)?;
    }
    if (result.solutions == 0) != first_solution.is_none() {
        return Err("SAT driver did not return a solution board".into());
    }
    Ok(Solution {
        cubes: Some(result.cubes),
        cubes_solved: Some(result.cubes_solved),
        ..Solution::from_canonical(
            Engine::Sat,
            board,
            result.solutions as u64,
            first_solution,
            started,
        )
    })
}

/// Exactly one request and one reply; errors also use the stdout JSON protocol.
pub fn run(reader: impl BufRead, mut writer: impl Write) -> io::Result<bool> {
    let mut line = String::new();
    let result = (|| {
        let mut limited = reader.take(MAX_PROTOCOL_BYTES + 1);
        limited.read_line(&mut line).map_err(|e| e.to_string())?;
        if line.len() as u64 > MAX_PROTOCOL_BYTES {
            return Err("request exceeds 1 MiB".into());
        }
        let request = serde_json::from_str::<Request>(&line).map_err(|e| e.to_string())?;
        run_request(&request, &std::env::var(STRATEGY).unwrap_or_default())
    })();
    let success = result.is_ok();
    let reply = match result {
        Ok(solution) => Reply::Solved(solution),
        Err(error) => Reply::Error { error },
    };
    serde_json::to_writer(&mut writer, &reply)?;
    writeln!(writer)?;
    writer.flush()?;
    Ok(success)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_workers_agree_on_decisions_and_unique_routes() {
        for (text, expected) in [
            ("1..1", 1),
            ("1\n.\n.\n1", 1),
            ("1...1\n2...2", 1),
            ("1.2\n...\n2.1", 0),
            ("..1..\n.....\n.2.2.\n.....\n..1..", 2),
            (include_str!("../bench/smoke.txt"), 2),
        ] {
            let board = Board::parse(text).unwrap();
            let mut unique = None;
            for (engine, strategy) in [
                (Engine::Dfs, "edges"),
                (Engine::Dfs, "wide"),
                (Engine::Sat, "coop"),
                (Engine::Sat, "whole"),
                (Engine::Sat, "diagonal"),
                (Engine::Sat, "left"),
                (Engine::Sat, "right"),
                (Engine::Sat, "ids"),
            ] {
                let request = Request {
                    engine,
                    puzzle_text: text.into(),
                    threads: if engine == Engine::Dfs || strategy == "coop" {
                        3
                    } else {
                        1
                    },
                    race_budget: 2,
                };
                let result = run_request(&request, strategy).unwrap();
                assert_eq!(result.solutions, expected, "{strategy}: {text}");
                if let Some(links) = result.first_solution {
                    board.pair_ids(&links).unwrap();
                    if expected == 1 {
                        assert_eq!(unique.get_or_insert_with(|| links.clone()), &links);
                    }
                } else {
                    assert_eq!(expected, 0);
                }
            }
        }
    }

    #[test]
    fn worker_counts_and_original_orientation_masks() {
        // Handmade horizontal lanes; the rectangular case detects transposed masks.
        for (text, expected) in [
            ("---\n1.1\n2.2\n3.3\n---", 1),
            ("------\n1....1\n2....2\n3....3\n------", 1),
            ("---\n1.2\n...\n2.1\n---", 0),
        ] {
            let request = Request {
                engine: Engine::Dfs,
                puzzle_text: text.into(),
                threads: 1,
                race_budget: DEFAULT_RACE_BUDGET,
            };
            let mut message = serde_json::to_vec(&request).unwrap();
            message.push(b'\n');
            let mut output = Vec::new();
            assert!(run(message.as_slice(), &mut output).unwrap());
            assert_eq!(output.iter().filter(|&&c| c == b'\n').count(), 1);
            let Reply::Solved(solution) = serde_json::from_slice(&output).unwrap() else {
                panic!("expected a solution reply");
            };
            assert_eq!(solution.solutions, expected);
            assert!(solution.direction < 8);
            assert!(solution.elapsed_seconds >= 0.0);
            let board = Board::parse(text).unwrap();
            if expected == 0 {
                assert!(solution.first_solution.is_none());
            } else {
                let links = solution.first_solution.unwrap();
                let colors = crate::links::pair_ids(&board.puzzle, &links).unwrap();
                for row in 0..board.puzzle.height {
                    let offset = row * board.puzzle.width;
                    assert_eq!(links[offset], 2);
                    assert_eq!(links[offset + board.puzzle.width - 1], 8);
                    for x in 1..board.puzzle.width - 1 {
                        assert_eq!(links[offset + x], 10);
                    }
                    assert!(colors[offset..offset + board.puzzle.width]
                        .iter()
                        .all(|&pair| usize::from(pair) == row + 1));
                }
            }
        }
    }

    #[test]
    fn multiple_solutions_match_selected_direction_api() {
        let request = Request {
            engine: Engine::Dfs,
            puzzle_text: "-----\n..1..\n.....\n.2.2.\n.....\n..1..\n-----".into(),
            threads: 1,
            race_budget: DEFAULT_RACE_BUDGET,
        };
        let solution = solve_request(&request).unwrap();
        assert_eq!(solution.solutions, 2);
        let board = Board::parse(&request.puzzle_text).unwrap();
        let reference = rowscan_dfs::solve_with(
            &board.puzzle,
            solution.direction,
            &Options {
                memo_bits: 0,
                ..Options::default()
            },
        );
        assert_eq!(solution.solutions, reference.solutions);
        crate::links::pair_ids(&board.puzzle, solution.first_solution.as_ref().unwrap()).unwrap();
    }

    #[test]
    fn sat_and_dfs_agree_on_handmade_boards() {
        for text in [
            "---\n1.1\n2.2\n3.3\n---",
            "------\n1....1\n2....2\n3....3\n------",
            "---\n123\n...\n123\n---",
            "---\n1.2\n...\n2.1\n---",
            "-----\n..1..\n.....\n.2.2.\n.....\n..1..\n-----",
        ] {
            let mut request = Request {
                engine: Engine::Dfs,
                puzzle_text: text.into(),
                threads: 1,
                race_budget: DEFAULT_RACE_BUDGET,
            };
            let dfs = solve_request(&request).unwrap();
            request.engine = Engine::Sat;
            let sat = solve_request(&request).unwrap();
            assert_eq!(sat.solutions, dfs.solutions.min(2), "{text}");
            if sat.solutions < 2 {
                assert_eq!(sat.first_solution, dfs.first_solution, "{text}");
            }
            assert!(sat.cubes.is_some());
        }
    }

    #[test]
    fn sat_encoding_roundtrips_long_gaps_and_large_pair_ids() {
        let board =
            Board::parse("----------------------\n1....................1\n----------------------")
                .unwrap();
        assert_eq!(Board::parse(&sat_url(&board)).unwrap().puzzle, board.puzzle);
        let mut board = board;
        board.puzzle.width = 64;
        board.puzzle.height = 2;
        board.puzzle.pairs = 64;
        board.puzzle.cells = (1..=64).chain(1..=64).collect();
        assert_eq!(Board::parse(&sat_url(&board)).unwrap().puzzle, board.puzzle);
    }

    #[test]
    fn protocol_rejects_invalid_requests_without_panicking() {
        for input in [
            "",
            "not json\n",
            r#"{"engine":"dfs","puzzle_text":"bad","threads":0,"race_budget":1}"#,
            r#"{"engine":"dfs","puzzle_text":"bad","threads":257,"race_budget":1}"#,
            r#"{"engine":"sat","puzzle_text":"bad","threads":1,"race_budget":0}"#,
            r#"{"engine":"sat","puzzle_text":"bad","threads":1,"race_budget":1}"#,
        ] {
            let mut output = Vec::new();
            assert!(!run(input.as_bytes(), &mut output).unwrap());
            assert_eq!(output.iter().filter(|&&c| c == b'\n').count(), 1);
            assert!(matches!(
                serde_json::from_slice(&output).unwrap(),
                Reply::Error { .. }
            ));
        }
    }

    #[test]
    fn oversized_request_is_a_protocol_error() {
        let input = vec![b' '; MAX_PROTOCOL_BYTES as usize + 2];
        let mut output = Vec::new();
        assert!(!run(input.as_slice(), &mut output).unwrap());
        let Reply::Error { error } = serde_json::from_slice(&output).unwrap() else {
            panic!("expected an error reply");
        };
        assert!(error.contains("1 MiB"));
    }
}
