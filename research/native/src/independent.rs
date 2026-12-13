//! Independent brute-force path enumerator: no union-find, domains, trail, worklist,
//! activity, or solver clauses. Enumerating disjoint simple clue-to-clue paths is
//! exactly enumerating degree/cycle/label-valid edge assignments.
use crate::{solver::Options, Problem};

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
    models: Vec<Vec<u8>>,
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
            models: vec![],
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
        let mut model = vec![];
        for y in 0..self.h {
            for x in 0..self.w {
                if x + 1 < self.w {
                    model.push(if self.hline[y * (self.w - 1) + x] {
                        1
                    } else {
                        2
                    });
                }
                if y + 1 < self.h {
                    model.push(if self.vline[y * self.w + x] { 1 } else { 2 });
                }
            }
        }
        self.models.push(model);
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
}
pub(crate) fn models(p: &Problem, o: &Options) -> Vec<Vec<u8>> {
    assert!(
        p.height() <= 4 && p.width() <= 4,
        "--check-learnts requires a board no larger than 4x4"
    );
    let mut o = o.clone();
    o.max_solutions = usize::MAX;
    let mut brute = Brute::new(p, &o);
    brute.pair(0);
    brute.models
}
