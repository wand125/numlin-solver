//! Independent brute-force path enumerator: no union-find, domains, trail, worklist,
//! activity, or solver clauses. Enumerating disjoint simple clue-to-clue paths is
//! exactly enumerating degree/cycle/label-valid edge assignments.
use numlin_native::{
    solver::{solve, Options, Order, Phase},
    Problem,
};

struct Brute {
    h: usize,
    w: usize,
    clues: Vec<usize>,
    pairs: Vec<(usize, usize)>,
    used: Vec<bool>,
    degree: Vec<u8>,
    hline: Vec<bool>,
    vline: Vec<bool>,
    count: usize,
    sat_count: usize,
    max: usize,
    full: bool,
    exact: bool,
    short: bool,
    shortcut: bool,
}
impl Brute {
    fn new(p: &Problem, o: &Options) -> Self {
        let (h, w) = (p.height(), p.width());
        let mut labels = vec![];
        let mut groups: Vec<Vec<usize>> = vec![];
        let mut clues = vec![0; h * w];
        for y in 0..h {
            for x in 0..w {
                if let Some(v) = p[(y, x)] {
                    let k = if let Some(k) = labels.iter().position(|&a| a == v) {
                        k
                    } else {
                        labels.push(v);
                        groups.push(vec![]);
                        labels.len() - 1
                    };
                    groups[k].push(y * w + x);
                    clues[y * w + x] = k + 1;
                }
            }
        }
        let pairs = groups
            .into_iter()
            .map(|g| {
                assert_eq!(g.len(), 2);
                (g[0], g[1])
            })
            .collect();
        Self {
            h,
            w,
            clues,
            pairs,
            used: vec![false; h * w],
            degree: vec![0; h * w],
            hline: vec![false; h * (w - 1)],
            vline: vec![false; (h - 1) * w],
            count: 0,
            sat_count: 0,
            max: o.max_solutions,
            full: o.full_cover,
            exact: o.full_cover_exact,
            short: o.short_only,
            shortcut: o.shortcuts,
        }
    }
    fn edge(&self, a: usize, b: usize) -> bool {
        if a / self.w == b / self.w {
            self.hline[a / self.w * (self.w - 1) + a.min(b) % self.w]
        } else {
            self.vline[a.min(b) / self.w * self.w + a % self.w]
        }
    }
    fn set(&mut self, a: usize, b: usize, v: bool) {
        if a / self.w == b / self.w {
            self.hline[a / self.w * (self.w - 1) + a.min(b) % self.w] = v;
        } else {
            self.vline[a.min(b) / self.w * self.w + a % self.w] = v;
        }
        if v {
            self.degree[a] += 1;
            self.degree[b] += 1;
        } else {
            self.degree[a] -= 1;
            self.degree[b] -= 1;
        }
    }
    fn may_line(&self, a: usize, b: usize, final_check: bool) -> bool {
        self.edge(a, b)
            || (!final_check
                && self.degree[a] < if self.clues[a] > 0 { 1 } else { 2 }
                && self.degree[b] < if self.clues[b] > 0 { 1 } else { 2 })
    }
    fn canon(&self, final_check: bool) -> bool {
        self.canon_region(final_check, 0, self.h - 1, 0, self.w - 1)
    }
    fn canon_region(&self, final_check: bool, y0: usize, y1: usize, x0: usize, x1: usize) -> bool {
        if self.exact {
            return true;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let a = y * self.w + x;
                let b = a + 1;
                let c = a + self.w;
                let d = c + 1;
                if [
                    self.edge(a, b),
                    self.edge(a, c),
                    self.edge(b, d),
                    self.edge(c, d),
                ]
                .iter()
                .filter(|&&v| v)
                .count()
                    > 2
                {
                    return false;
                }
                if self.clues[d] == 0 && self.edge(a, b) && self.edge(a, c) {
                    if y == self.h - 2
                        || x == self.w - 2
                        || !self.may_line(d, d + 1, final_check)
                        || !self.may_line(d, d + self.w, final_check)
                    {
                        return false;
                    }
                }
                if self.clues[c] == 0 && self.edge(a, b) && self.edge(b, d) {
                    if y == self.h - 2
                        || x == 0
                        || !self.may_line(c, c - 1, final_check)
                        || !self.may_line(c, c + self.w, final_check)
                    {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn finished(&mut self) {
        if self.full && self.degree.iter().any(|&d| d == 0) {
            return;
        }
        if self.short && !(0..self.h * self.w).any(|v| self.clues[v] == 0 && self.degree[v] == 0) {
            return;
        }
        if !self.canon(true) {
            return;
        }
        let sat_valid = self.shortcut_valid();
        if sat_valid {
            self.sat_count += 1;
        }
        if self.shortcut && !sat_valid {
            return;
        }
        self.count += 1;
    }
    fn shortcut_valid(&self) -> bool {
        if !self.full {
            // Reconstruct labels by a fresh flood-fill, independently of the path stack.
            let mut label = vec![0; self.h * self.w];
            for &(start, _) in &self.pairs {
                let mut stack = vec![start];
                label[start] = self.clues[start];
                while let Some(a) = stack.pop() {
                    for b in self.neighbors(a) {
                        if label[b] == 0 && self.edge(a, b) {
                            label[b] = label[a];
                            stack.push(b);
                        }
                    }
                }
            }
            for stride in [1, self.w] {
                let lines = if stride == 1 { self.h } else { self.w };
                let len = if stride == 1 { self.w } else { self.h };
                for l in 0..lines {
                    let start = if stride == 1 { l * self.w } else { l };
                    let mut previous = None;
                    for i in 0..len {
                        let a = start + i * stride;
                        if label[a] != 0 {
                            if let Some(b) = previous {
                                if label[a] == label[b] && (a - b > stride || !self.edge(a, b)) {
                                    return false;
                                }
                            }
                            previous = Some(a);
                        }
                    }
                }
            }
        }
        true
    }
    fn neighbors(&self, a: usize) -> Vec<usize> {
        let mut out = vec![];
        if a >= self.w {
            out.push(a - self.w);
        }
        if a % self.w + 1 < self.w {
            out.push(a + 1);
        }
        if a + self.w < self.h * self.w {
            out.push(a + self.w);
        }
        if a % self.w > 0 {
            out.push(a - 1);
        }
        out
    }
    fn pair(&mut self, k: usize) {
        if self.count >= self.max {
            return;
        }
        if k == self.pairs.len() {
            self.finished();
            return;
        }
        let (a, b) = self.pairs[k];
        self.used[a] = true;
        self.path(k, a, b);
        self.used[a] = false;
    }
    fn path(&mut self, k: usize, a: usize, target: usize) {
        if self.count >= self.max {
            return;
        }
        if a == target {
            self.pair(k + 1);
            return;
        }
        for b in self.neighbors(a) {
            if self.used[b] || (self.clues[b] != 0 && b != target) {
                continue;
            }
            self.used[b] = true;
            self.set(a, b, true);
            let y0 = (a / self.w).min(b / self.w).saturating_sub(2);
            let y1 = ((a / self.w).max(b / self.w) + 1).min(self.h - 1);
            let x0 = (a % self.w).min(b % self.w).saturating_sub(2);
            let x1 = ((a % self.w).max(b % self.w) + 2).min(self.w - 1);
            if self.canon_region(false, y0, y1, x0, x1) && self.reachable(k, b, target) {
                self.path(k, b, target);
            }
            self.set(a, b, false);
            self.used[b] = false;
        }
    }
    fn reachable(&self, k: usize, head: usize, target: usize) -> bool {
        // A separate flood for each outstanding pair through currently free cells.
        // Paths already laid are obstacles; other clues are obstacles too.
        for pair in k..self.pairs.len() {
            let (start, end) = if pair == k {
                (head, target)
            } else {
                self.pairs[pair]
            };
            let mut seen = [false; 81];
            let mut stack = [0usize; 81];
            let mut len = 1;
            stack[0] = start;
            seen[start] = true;
            while len > 0 && !seen[end] {
                len -= 1;
                let v = stack[len];
                for b in self.neighbors(v) {
                    if !seen[b] && (b == end || (!self.used[b] && self.clues[b] == 0)) {
                        seen[b] = true;
                        stack[len] = b;
                        len += 1;
                    }
                }
            }
            if !seen[end] {
                return false;
            }
        }
        true
    }
    fn count(mut self) -> usize {
        self.pair(0);
        self.count
    }
    fn counts(mut self) -> (usize, usize) {
        self.pair(0);
        (self.count, self.sat_count)
    }
}
fn board(h: usize, w: usize, entries: &[(usize, usize, i32)]) -> Problem {
    let mut p = Problem::new(h, w, None);
    for &(y, x, v) in entries {
        p[(y, x)] = Some(v);
    }
    p
}
#[test]
fn exhaustive_small_boards() {
    for h in 1..=3 {
        for w in 2..=4 {
            for a in 0..h * w {
                for b in a + 1..h * w {
                    let p = board(h, w, &[(a / w, a % w, 0), (b / w, b % w, 0)]);
                    for (full, exact) in [(false, false), (true, false), (true, true)] {
                        for shortcuts in [false, true] {
                            let o = Options {
                                max_solutions: 100_000,
                                full_cover: full,
                                full_cover_exact: exact,
                                shortcuts,
                                restarts: false,
                                ..Options::default()
                            };
                            let expected = Brute::new(&p, &o).count();
                            let result = solve(&p, &o);
                            assert!(result.complete);
                            assert_eq!(
                                result.solutions, expected,
                                "{h}x{w} {a} {b}, full={full}, shortcuts={shortcuts}"
                            );
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn modes_and_parallel_undo() {
    let p = board(4, 4, &[(0, 0, 0), (2, 3, 0), (1, 2, 1), (3, 0, 1)]);
    for full in [false, true] {
        for short in [false, true] {
            for order in [Order::Static, Order::Activity] {
                for phase in [Phase::Line, Phase::NoLine, Phase::Saved] {
                    for threads in [1, 2, 4] {
                        let o = Options {
                            max_solutions: 100_000,
                            full_cover: full,
                            short_only: short,
                            order,
                            phase,
                            threads,
                            ..Options::default()
                        };
                        let expected =
                            Brute::new(&p, &o)
                                .count()
                                .min(if short { 1 } else { 100_000 });
                        let s = solve(&p, &o);
                        assert_eq!(s.solutions, expected);
                    }
                }
            }
        }
    }
}
#[test]
fn full_cover_reference_counterexample() {
    let p = board(2, 2, &[(0, 0, 1), (0, 1, 1)]);
    let o = Options {
        full_cover: true,
        max_solutions: 5,
        ..Options::default()
    };
    assert_eq!(Brute::new(&p, &o).count(), 0);
    assert_eq!(solve(&p, &o).solutions, 0);
    let exact = Options {
        full_cover_exact: true,
        ..o.clone()
    };
    assert_eq!(Brute::new(&p, &exact).count(), 1);
    assert_eq!(solve(&p, &exact).solutions, 1);
    assert_eq!(
        solve(
            &p,
            &Options {
                short_only: true,
                max_solutions: 0,
                ..Options::default()
            }
        )
        .solutions,
        1
    );
    assert_eq!(
        solve(
            &p,
            &Options {
                shortcuts: false,
                max_solutions: 100,
                ..Options::default()
            }
        )
        .solutions,
        1
    );
}
#[test]
fn reference_shortcuts_and_restart_enumeration() {
    for (seed, expected, explicit) in [("seed1009", 6, 13), ("seed1025", 2, 9)] {
        let line = include_str!("../generated_instances.txt")
            .lines()
            .find(|s| s.contains(seed))
            .unwrap();
        let p = numlin_native::urls::decode_url(line.split_whitespace().last().unwrap());
        let o = Options {
            max_solutions: 1000,
            shortcuts: false,
            ..Options::default()
        };
        assert_eq!(solve(&p, &o).solutions, explicit);
        for threads in [1, 4] {
            for phase in [Phase::Line, Phase::NoLine, Phase::Saved] {
                for restarts in [false, true] {
                    let o = Options {
                        max_solutions: 1000,
                        threads,
                        phase,
                        restarts,
                        ..Options::default()
                    };
                    let s = solve(&p, &o);
                    assert!(s.complete);
                    assert_eq!(s.solutions, expected, "{seed}, {o:?}");
                }
            }
        }
    }
}
#[test]
#[ignore = "200 independent brute-force enumerations on 6x6..9x9 boards"]
fn randomized_200() {
    let mut seed = 0x912b_c641_55a3_cdefu64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    for case in 0..200 {
        let h = 6 + random() % 4;
        let w = 6 + random() % 4;
        let pairs = 2 + random() % 3;
        let mut p = Problem::new(h, w, None);
        for label in 0..pairs {
            for _ in 0..2 {
                loop {
                    let v = random() % (h * w);
                    if p[(v / w, v % w)].is_none() {
                        p[(v / w, v % w)] = Some(label as i32);
                        break;
                    }
                }
            }
        }
        eprintln!("random oracle case {case}: {h}x{w}, {pairs} pairs");
        let o = Options {
            max_solutions: 100_000,
            restarts: false,
            shortcuts: false,
            ..Options::default()
        };
        let (expected, mut sat_expected) = Brute::new(&p, &o).counts();
        let s = solve(&p, &o);
        assert_eq!(s.solutions, expected, "case {case}: {p:?}");
        let sat_options = Options {
            shortcuts: true,
            ..o.clone()
        };
        if expected == o.max_solutions {
            sat_expected = Brute::new(&p, &sat_options).count();
        }
        assert_eq!(
            solve(&p, &sat_options).solutions,
            sat_expected,
            "SAT mode case {case}: {p:?}"
        );
        if case % 10 == 0 {
            eprintln!("random oracle: {case}/200");
        }
    }
}

#[test]
fn learnts_hold_in_independently_enumerated_models() {
    for (h, w, entries) in [
        (3, 3, vec![(0, 0, 1), (2, 2, 1)]),
        (3, 3, vec![(0, 0, 1), (2, 2, 1), (0, 2, 2), (2, 0, 2)]),
        (4, 4, vec![(0, 0, 1), (3, 3, 1)]),
        (4, 4, vec![(0, 0, 1), (2, 3, 1), (1, 2, 2), (3, 0, 2)]),
        (4, 4, vec![(0, 1, 1), (2, 3, 1), (1, 1, 2), (3, 0, 2)]),
    ] {
        let p = board(h, w, &entries);
        for (full, exact) in [(false, false), (true, false), (true, true)] {
            for (native_first, label_literals) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                for shortcuts in [false, true] {
                    let o = Options {
                        full_cover: full,
                        full_cover_exact: exact,
                        native_first,
                        label_literals,
                        shortcuts,
                        check_learnts: true,
                        max_solutions: 100_000,
                        ..Options::default()
                    };
                    let expected = Brute::new(&p, &o).count();
                    let s = solve(&p, &o);
                    assert!(s.complete);
                    assert_eq!(s.solutions, expected);
                    let eager = solve(
                        &p,
                        &Options {
                            eager_reasons: true,
                            ..o.clone()
                        },
                    );
                    assert!(eager.complete);
                    assert_eq!(
                        (
                            s.solutions,
                            s.decisions,
                            s.conflicts,
                            s.propagations,
                            s.learnts,
                            s.learnt_literals,
                            s.restarts
                        ),
                        (
                            eager.solutions,
                            eager.decisions,
                            eager.conflicts,
                            eager.propagations,
                            eager.learnts,
                            eager.learnt_literals,
                            eager.restarts
                        )
                    );
                    let chronological = solve(
                        &p,
                        &Options {
                            backjump: false,
                            ..o
                        },
                    );
                    assert_eq!(s.solutions, chronological.solutions);
                    assert!(chronological.complete);
                }
            }
        }
    }
}
