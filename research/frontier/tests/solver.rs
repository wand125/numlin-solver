use numlin_frontier::{grid_edges, solve, Options, SolveError};
use numlin_native::transform::transform_problem;
use numlin_native::urls::decode_url;
use numlin_native::Problem;

fn problem(rows: &[&[i32]]) -> Problem {
    let mut p = Problem::new(rows.len(), rows[0].len(), None);
    for (y, row) in rows.iter().enumerate() {
        for (x, &c) in row.iter().enumerate() {
            if c != 0 {
                p[(y, x)] = Some(c);
            }
        }
    }
    p
}

/// Independent graph checker: actual degrees, then DFS over each nonempty
/// component. Checking edge_count = vertex_count - 1 explicitly rejects cycles.
fn valid_solution(p: &Problem, chosen: &[bool]) -> bool {
    let w = p.width();
    let n = w * p.height();
    let edges = grid_edges(p.height(), w);
    if chosen.len() != edges.len() {
        return false;
    }
    // A grid vertex has at most four neighbors. Fixed storage keeps the
    // exhaustive enumeration inexpensive without using DP state semantics.
    let mut neighbors = vec![[0; 4]; n];
    let mut degree = vec![0; n];
    for (&(u, v), &line) in edges.iter().zip(chosen) {
        if line {
            neighbors[u][degree[u]] = v;
            neighbors[v][degree[v]] = u;
            degree[u] += 1;
            degree[v] += 1;
        }
    }
    for (v, &d) in degree.iter().enumerate() {
        if p[(v / w, v % w)].is_some() {
            if d != 1 {
                return false;
            }
        } else if d != 0 && d != 2 {
            return false;
        }
    }
    let mut seen = vec![false; n];
    let mut stack = Vec::with_capacity(n);
    for v in 0..n {
        if degree[v] == 0 || seen[v] {
            continue;
        }
        let mut vertices = 0;
        let mut degree_sum = 0;
        let mut clues = Vec::new();
        stack.push(v);
        seen[v] = true;
        while let Some(u) = stack.pop() {
            vertices += 1;
            degree_sum += degree[u];
            if let Some(c) = p[(u / w, u % w)] {
                clues.push(c);
            }
            for &other in &neighbors[u][..degree[u]] {
                if !seen[other] {
                    seen[other] = true;
                    stack.push(other);
                }
            }
        }
        if degree_sum / 2 != vertices - 1 || clues.len() != 2 || clues[0] != clues[1] {
            return false;
        }
    }
    true
}

// Independent cell masks, built from the geometric boundary definition.
fn cell_masks(p: &Problem) -> Vec<u64> {
    let w = p.width();
    let edges = grid_edges(p.height(), w);
    let mut masks = Vec::new();
    for y in 0..p.height() - 1 {
        for x in 0..w - 1 {
            let a = y * w + x;
            let boundary = [
                (a, a + 1),
                (a, a + w),
                (a + 1, a + w + 1),
                (a + w, a + w + 1),
            ];
            let mut mask = 0;
            for edge in boundary {
                mask |= 1 << edges.iter().position(|&e| e == edge).unwrap();
            }
            masks.push(mask);
        }
    }
    masks
}

fn without_detour(p: &Problem, chosen: &[bool]) -> bool {
    let mask = chosen
        .iter()
        .enumerate()
        .fold(0u64, |mask, (i, &line)| mask | (u64::from(line) << i));
    cell_masks(p)
        .iter()
        .all(|&cell| (mask & cell).count_ones() < 3)
}

fn brute_force_counts(p: &Problem) -> (u64, u64) {
    let edges = grid_edges(p.height(), p.width());
    let m = edges.len();
    assert!(m <= 24);
    let mut incident = vec![0u64; p.height() * p.width()];
    for (i, &(u, v)) in edges.iter().enumerate() {
        incident[u] |= 1 << i;
        incident[v] |= 1 << i;
    }
    let mut degrees: Vec<_> = incident
        .into_iter()
        .enumerate()
        .map(|(v, mask)| (mask, p[(v / p.width(), v % p.width())].is_some()))
        .collect();
    // Cheap degree checks reject most subsets before graph allocations;
    // checking clues first makes exhaustive 4x4 enumeration practical.
    degrees.sort_by_key(|&(_, clue)| !clue);
    let cells = cell_masks(p);
    let mut chosen = vec![false; m];
    let mut raw = 0;
    let mut no_detour = 0;
    for mask in 0u64..(1u64 << m) {
        if !degrees.iter().all(|&(incident, clue)| {
            let d = (mask & incident).count_ones();
            if clue {
                d == 1
            } else {
                d == 0 || d == 2
            }
        }) {
            continue;
        }
        for (i, line) in chosen.iter_mut().enumerate() {
            *line = mask & (1 << i) != 0;
        }
        if valid_solution(p, &chosen) {
            raw += 1;
            if cells.iter().all(|&cell| (mask & cell).count_ones() < 3) {
                no_detour += 1;
            }
        }
    }
    (raw, no_detour)
}

fn brute_force(p: &Problem) -> u64 {
    brute_force_counts(p).0
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 32) as usize
    }
}

#[test]
fn random_tiny_boards_match_all_edge_subsets() {
    let mut rng = Lcg(0xa6e4_52b9_c730_d815);
    for case in 0..67 {
        let (h, w) = if case < 51 {
            [(3, 3), (3, 4), (4, 3)][case % 3]
        } else {
            (4, 4)
        };
        let mut p = Problem::new(h, w, None);
        let mut cells: Vec<_> = (0..h * w).collect();
        for i in (1..cells.len()).rev() {
            cells.swap(i, rng.next() % (i + 1));
        }
        let pairs = 1 + rng.next() % 3;
        for pair in 0..pairs {
            for &v in &cells[pair * 2..pair * 2 + 2] {
                p[(v / w, v % w)] = Some(pair as i32 + 1);
            }
        }
        let (raw, filtered) = brute_force_counts(&p);
        assert!(filtered <= raw);
        for bracket in [false, true] {
            let mut raw_count = 0;
            for no_detour in [false, true] {
                let result = solve(
                    &p,
                    &Options {
                        bracket,
                        no_detour,
                        ..Options::default()
                    },
                )
                .unwrap();
                let expected = if no_detour { filtered } else { raw };
                assert_eq!(
                    result.count, expected,
                    "case {case}, bracket={bracket}, no_detour={no_detour}, {p:?}"
                );
                if no_detour {
                    assert!(result.count <= raw_count, "case {case}, {p:?}");
                } else {
                    raw_count = result.count;
                }
                if expected > 0 {
                    let answer = result.answer.as_ref().unwrap();
                    assert!(valid_solution(&p, answer), "case {case}");
                    assert!(!no_detour || without_detour(&p, answer), "case {case}");
                } else {
                    assert!(result.answer.is_none());
                }
            }
        }
    }
}

#[test]
fn hand_example_reconstructs_in_every_orientation() {
    let p = problem(&[&[2, 1, 0, 2], &[0, 0, 0, 3], &[0, 1, 0, 0], &[0, 0, 0, 3]]);
    let mut count = None;
    for k in 0..8 {
        let p = transform_problem(&p, k);
        for bracket in [false, true] {
            let result = solve(
                &p,
                &Options {
                    bracket,
                    ..Options::default()
                },
            )
            .unwrap();
            assert!(result.count > 0);
            assert!(valid_solution(&p, result.answer.as_ref().unwrap()));
            assert_eq!(*count.get_or_insert(result.count), result.count);
        }
    }
}

#[test]
fn terminal_chord_can_cross_an_existing_partial_path() {
    let p = problem(&[&[0, 0, 0, 0], &[2, 0, 2, 0], &[1, 0, 0, 1]]);
    assert_eq!(brute_force(&p), 6);
    for bracket in [false, true] {
        let result = solve(
            &p,
            &Options {
                bracket,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(result.count, 6, "bracket={bracket}");
        assert!(valid_solution(&p, result.answer.as_ref().unwrap()));
    }
}

#[test]
fn known_url_decodes_and_matches_brute_force() {
    // Clues at the opposite corners; m encodes seven empty cells.
    let p = decode_url("https://puzz.link/p?numlin/3/3/1m1");
    assert_eq!(p, problem(&[&[1, 0, 0], &[0, 0, 0], &[0, 0, 1]]));
    assert_eq!(brute_force(&p), 12);
    for bracket in [false, true] {
        for answer in [false, true] {
            let result = solve(
                &p,
                &Options {
                    bracket,
                    answer,
                    ..Options::default()
                },
            )
            .unwrap();
            assert_eq!(result.count, 12);
            assert_eq!(result.answer.is_some(), answer);
            if let Some(answer) = result.answer {
                assert!(valid_solution(&p, &answer));
            }
        }
    }
}

#[test]
fn empty_thin_boards_and_unused_cells() {
    let cases = [
        problem(&[&[0]]),
        problem(&[&[0, 0], &[0, 0]]), // The four-edge cycle must be rejected.
        problem(&[&[1, 1], &[0, 0]]), // Direct AND detouring paths are counted.
        problem(&[&[1, 0, 1, 0]]),
        problem(&[&[1], &[0], &[1], &[0]]),
        problem(&[&[1, 2, 1, 2]]),
        problem(&[&[100_000, 0, 100_000]]),
    ];
    for p in cases {
        let (raw, filtered) = brute_force_counts(&p);
        for bracket in [false, true] {
            for no_detour in [false, true] {
                let result = solve(
                    &p,
                    &Options {
                        bracket,
                        no_detour,
                        ..Options::default()
                    },
                )
                .unwrap();
                assert_eq!(
                    result.count,
                    if no_detour { filtered } else { raw },
                    "{p:?}"
                );
                if let Some(answer) = result.answer {
                    assert!(valid_solution(&p, &answer));
                    assert!(!no_detour || without_detour(&p, &answer));
                }
            }
        }
    }
    assert_eq!(brute_force(&problem(&[&[1, 1], &[0, 0]])), 2);
}

#[test]
fn unit_cell_detours_are_rejected_in_every_orientation() {
    let p = problem(&[&[1, 1], &[0, 0]]);
    for k in 0..8 {
        let p = transform_problem(&p, k);
        assert_eq!(brute_force_counts(&p), (2, 1));
        for bracket in [false, true] {
            for answer in [false, true] {
                let result = solve(
                    &p,
                    &Options {
                        bracket,
                        answer,
                        no_detour: true,
                        ..Options::default()
                    },
                )
                .unwrap();
                assert_eq!(result.count, 1, "transform={k}, bracket={bracket}");
                assert_eq!(result.answer.is_some(), answer);
                if let Some(answer) = result.answer {
                    assert!(valid_solution(&p, &answer));
                    assert!(without_detour(&p, &answer));
                }
            }
        }
    }
}

#[test]
fn memory_mode_and_state_limit() {
    let p = decode_url("https://puzz.link/p?numlin/3/3/1m1");
    let stored = solve(&p, &Options::default()).unwrap();
    let rolling = solve(
        &p,
        &Options {
            answer: false,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(stored.count, rolling.count);
    assert_eq!(stored.stats.total_states, rolling.stats.total_states);
    assert_eq!(
        stored.stats.max_layer_states,
        rolling.stats.max_layer_states
    );
    assert!(rolling.answer.is_none());
    for limit in [0, 1] {
        match solve(
            &p,
            &Options {
                max_states: limit,
                ..Options::default()
            },
        )
        .unwrap_err()
        {
            SolveError::MaxStates {
                layer,
                states,
                stats,
            } => {
                assert_eq!(states, limit + 1);
                assert_eq!(stats.max_layer_states, states);
                assert!(stats.total_states >= states as u128);
                if limit == 0 {
                    assert_eq!(layer, 0);
                } else {
                    assert!(layer > 0);
                }
            }
            other => panic!("unexpected error: {other}"),
        }
    }
    let exact = solve(
        &p,
        &Options {
            max_states: stored.stats.max_layer_states,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(exact.count, stored.count);
}

#[test]
fn invalid_clues_are_reported() {
    for p in [problem(&[&[1]]), problem(&[&[1, 1, 1]])] {
        assert!(matches!(
            solve(&p, &Options::default()),
            Err(SolveError::InvalidProblem(_))
        ));
    }
}
