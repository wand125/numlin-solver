use numlin_solver::worker::Reply;
use numlin_solver::{
    solve, Board, Engine, Options, Request, Selection, Solution, DEFAULT_RACE_BUDGET,
};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn neighbors(at: usize, n: usize) -> impl Iterator<Item = (usize, u8, u8)> {
    let (y, x) = (at / n, at % n);
    [
        (y > 0).then(|| (at - n, 1, 4)),
        (x + 1 < n).then_some((at + 1, 2, 8)),
        (y + 1 < n).then_some((at + n, 4, 1)),
        (x > 0).then(|| (at - 1, 8, 2)),
    ]
    .into_iter()
    .flatten()
}

/// Enumerate every simple path for one pair at a time, including all detours.
/// Clues of other pairs and cells already used by a path are unavailable.
struct Enumeration<'a> {
    n: usize,
    clues: &'a [usize],
    ends: Vec<(usize, usize)>,
    links: Vec<u8>,
    count: u64,
    first: Option<Vec<u8>>,
}

impl Enumeration<'_> {
    fn extend(&mut self, pair: usize, at: usize, occupied: u64) {
        for (next, bit, opposite) in neighbors(at, self.n) {
            let end = next == self.ends[pair].1;
            let cell = 1u64 << next;
            if occupied & cell != 0 || (self.clues[next] != 0 && !end) {
                continue;
            }
            self.links[at] |= bit;
            self.links[next] |= opposite;
            if !end {
                self.extend(pair, next, occupied | cell);
            } else if pair + 1 < self.ends.len() {
                self.extend(pair + 1, self.ends[pair + 1].0, occupied | cell);
            } else {
                self.count += 1;
                if self.count == 1 {
                    self.first = Some(self.links.clone());
                }
            }
            self.links[at] ^= bit;
            self.links[next] ^= opposite;
        }
    }
}

fn enumerate(n: usize, clues: &[usize]) -> Enumeration<'_> {
    let ends = (1..=*clues.iter().max().unwrap())
        .map(|id| {
            let mut locations = (0..clues.len()).filter(|&i| clues[i] == id);
            (locations.next().unwrap(), locations.next().unwrap())
        })
        .collect();
    let mut search = Enumeration {
        n,
        clues,
        ends,
        links: vec![0; clues.len()],
        count: 0,
        first: None,
    };
    search.extend(0, search.ends[0].0, 0);
    search
}

fn generated(n: usize, seed: u64) -> Vec<usize> {
    let mut state = seed;
    let mut random = |limit: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as usize % limit
    };
    let mut path: Vec<_> = (0..n)
        .flat_map(|y| (0..n).map(move |x| y * n + if y % 2 == 0 { x } else { n - 1 - x }))
        .collect();
    for _ in 0..n * n {
        if random(2) == 1 {
            path.reverse();
        }
        let tip = *path.last().unwrap();
        let choices: Vec<_> = neighbors(tip, n)
            .map(|(cell, _, _)| cell)
            .filter(|&cell| cell != path[path.len() - 2])
            .collect();
        let neighbor = choices[random(choices.len())];
        let cut = path.iter().position(|&i| i == neighbor).unwrap() + 1;
        path[cut..].reverse();
    }
    let mut cells = vec![0; path.len()];
    let mut start = 0;
    let mut id = 1;
    while start < path.len() {
        let mut end = (start + 2 + random(4)).min(path.len());
        if end + 1 == path.len() {
            end += 1;
        }
        cells[path[start]] = id;
        cells[path[end - 1]] = id;
        id += 1;
        start = end;
    }
    if seed.is_multiple_of(3) {
        for i in (1..cells.len()).rev() {
            cells.swap(i, random(i + 1));
        }
    }
    cells
}

fn reference(exe: &Path, board: &Board, engine: Engine) -> Solution {
    let request = Request {
        engine,
        threads: 1,
        race_budget: DEFAULT_RACE_BUDGET,
        puzzle_text: board.to_text(),
    };
    let mut child = Command::new(exe)
        .arg("--worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        serde_json::to_string(&request).unwrap()
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let Reply::Solved(solution) = serde_json::from_slice(&output.stdout).unwrap() else {
        panic!("reference worker failed");
    };
    solution
}

#[test]
fn original_boards_agree_with_full_enumeration_and_optional_reference() {
    let reference_path = std::env::var_os("NUMLIN_REFERENCE_WORKER");
    let mut categories = [0; 3];
    for n in 4..=6 {
        for seed in 0..8 {
            let cells = generated(n, seed);
            let frame = "-".repeat(n);
            let rows: Vec<_> = cells
                .chunks(n)
                .map(|row| {
                    row.iter()
                        .map(|&v| if v == 0 { ".".into() } else { v.to_string() })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect();
            let board = Board::parse(&format!("{frame}\n{}\n{frame}", rows.join("\n"))).unwrap();
            let all = enumerate(n, &cells);
            categories[all.count.min(2) as usize] += 1;
            for (engine, threads) in [
                (Selection::Auto, 1),
                (Selection::Auto, 2),
                (Selection::Auto, 8),
                (Selection::Flow, 1),
                (Selection::Flow, 5),
            ] {
                let options = Options {
                    engine,
                    threads,
                    worker_executable: Some(env!("CARGO_BIN_EXE_numlin-solver").into()),
                    ..Options::default()
                };
                let result = solve(&board, &options).unwrap();
                let case = format!("{n}x{n} seed {seed} {engine:?}({threads})");
                assert_eq!(result.solutions, all.count.min(2), "{case}");
                if engine == Selection::Flow {
                    assert_eq!(result.engine, Engine::Sat);
                    assert!(result.cubes_solved.unwrap() <= result.cubes.unwrap());
                    if threads == 1 {
                        assert_eq!(result.cubes, Some(1));
                    }
                }
                if all.count <= 1 {
                    assert_eq!(result.first_solution, all.first, "{case}");
                }
            }
            for (selection, engine) in
                [(Selection::Dfs, Engine::Dfs), (Selection::Sat, Engine::Sat)]
            {
                let options = Options {
                    engine: selection,
                    threads: 1,
                    ..Options::default()
                };
                let result = solve(&board, &options).unwrap();
                let case = format!("{n}x{n} seed {seed} {engine:?}");
                assert_eq!(result.solutions.min(2), all.count.min(2), "{case}");
                assert_eq!(result.is_unique(), all.count == 1, "{case}");
                if all.count <= 1 {
                    assert_eq!(result.first_solution, all.first, "{case}");
                }
                if let Some(links) = &result.first_solution {
                    board.pair_ids(links).unwrap();
                }
                if let Some(exe) = &reference_path {
                    let original = reference(Path::new(exe), &board, engine);
                    assert_eq!(result.solutions, original.solutions, "{case}");
                    assert_eq!(result.is_unique(), original.is_unique(), "{case}");
                    assert_eq!(
                        result.canonical_solutions, original.canonical_solutions,
                        "{case}"
                    );
                    assert_eq!(result.first_solution, original.first_solution, "{case}");
                    assert_eq!(result.detour, original.detour, "{case}");
                }
            }
        }
    }
    eprintln!("exhaustive board counts [zero, one, multiple] = {categories:?}");
    assert!(categories.iter().all(|&n| n > 0));
}

#[test]
fn automatic_and_cooperative_search_cover_the_flow_threshold() {
    // A full row for each label leaves no space for alternative routes.
    let rows: Vec<_> = (1..=15)
        .map(|id| format!("{id} {} {id}", ["."; 13].join(" ")))
        .collect();
    let text = format!("---------------\n{}\n---------------", rows.join("\n"));
    let board = Board::parse(&text).unwrap();
    for (engine, threads, race_budget) in [
        (Selection::Auto, 1, DEFAULT_RACE_BUDGET),
        (Selection::Auto, 2, DEFAULT_RACE_BUDGET),
        (Selection::Auto, 8, DEFAULT_RACE_BUDGET),
        (Selection::Auto, 8, 10),
        (Selection::Flow, 8, DEFAULT_RACE_BUDGET),
    ] {
        let options = Options {
            engine,
            threads,
            race_budget,
            worker_executable: Some(env!("CARGO_BIN_EXE_numlin-solver").into()),
            ..Options::default()
        };
        let result = solve(&board, &options).unwrap();
        assert!(result.is_unique());
        if threads == 1 {
            assert_eq!(result.engine, Engine::Sat);
            assert_eq!(result.cubes, Some(1));
        }
        let links = result.first_solution.unwrap();
        assert_eq!(links.len(), 225);
        for row in links.as_chunks::<15>().0 {
            assert_eq!(row[0], 2);
            assert_eq!(&row[1..14], &[10; 13]);
            assert_eq!(row[14], 8);
        }
    }
}

#[test]
fn a_detour_changes_uniqueness_in_both_engines() {
    let board = Board::parse(include_str!("../bench/smoke.txt")).unwrap();
    for engine in [Selection::Dfs, Selection::Sat] {
        let result = solve(
            &board,
            &Options {
                engine,
                threads: 1,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(result.canonical_solutions, Some(1));
        assert_eq!(result.solutions, 2);
        assert!(!result.is_unique());
        // Replace the last edge of the third lane using the two empty cells below it.
        assert_eq!(result.detour, Some(vec![13, 18, 19, 14]));
    }
}
