use crate::Problem;
mod cdcl;
use cdcl::{AssignmentReason, Clause};
use std::rc::Rc;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

const NONE: usize = usize::MAX;
const UNKNOWN: u8 = 0;
const LINE: u8 = 1;
const NO: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Activity,
    Static,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Line,
    NoLine,
    Saved,
}
#[derive(Clone, Debug)]
pub struct Options {
    pub full_cover: bool,
    /// Disable geometric canonicalization for unrestricted full-cover counting.
    pub full_cover_exact: bool,
    pub short_only: bool,
    pub max_solutions: usize,
    pub order: Order,
    pub phase: Phase,
    pub restarts: bool,
    pub backjump: bool,
    pub native_first: bool,
    pub check_learnts: bool,
    pub label_literals: bool,
    pub active_edges: bool,
    pub eager_reasons: bool,
    pub threads: usize,
    pub diag: bool,
    pub wedge: bool,
    /// Reproduce PathPropagator's additional straight-shortcut canonicalization.
    pub shortcuts: bool,
    pub time_limit: Option<Duration>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            full_cover: false,
            full_cover_exact: false,
            short_only: false,
            max_solutions: 2,
            order: Order::Activity,
            phase: Phase::Saved,
            restarts: true,
            backjump: true,
            native_first: false,
            check_learnts: false,
            label_literals: true,
            active_edges: false,
            eager_reasons: false,
            threads: 1,
            diag: false,
            wedge: false,
            shortcuts: true,
            time_limit: None,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub solutions: usize,
    pub decisions: u64,
    pub conflicts: u64,
    pub propagations: u64,
    pub restarts: u64,
    pub backjumps: u64,
    pub skipped_levels: u64,
    pub maximum_depth: usize,
    pub cubes: usize,
    pub learnts: u64,
    pub learnt_literals: u64,
    pub reason_count: u64,
    pub reason_literals: u64,
    pub lazy_reasons: u64,
    pub reason_replays: u64,
    pub replay_literals: u64,
    pub learnt_db: usize,
    pub peak_learnt_db: usize,
    pub reductions: u64,
    pub deleted_clauses: u64,
    pub lbd_histogram: Vec<u64>,
    pub complete: bool,
    pub elapsed: Duration,
}

#[derive(Clone)]
pub struct Model {
    pub h: usize,
    pub w: usize,
    pub edges: Vec<(usize, usize)>,
    adjacent: Vec<[usize; 4]>,
    clue: Vec<usize>,
    labels: usize,
    terminals: Vec<Vec<usize>>,
    clauses: Vec<Vec<i32>>,
    incident: Vec<Vec<usize>>,
    pub horizontal: Vec<usize>,
    pub vertical: Vec<usize>,
}
impl Model {
    pub fn new(p: &Problem, o: &Options) -> Self {
        let (h, w) = (p.height(), p.width());
        let mut values = vec![];
        let mut clue = vec![0; h * w];
        for y in 0..h {
            for x in 0..w {
                if let Some(v) = p[(y, x)] {
                    let k = match values.iter().position(|&a| a == v) {
                        Some(k) => k,
                        None => {
                            values.push(v);
                            values.len() - 1
                        }
                    };
                    clue[y * w + x] = k + 1;
                }
            }
        }
        let m = h * (w - 1) + (h - 1) * w;
        let mut s = Self {
            h,
            w,
            edges: vec![],
            adjacent: vec![[m; 4]; h * w],
            clue,
            labels: values.len(),
            terminals: vec![vec![]; values.len()],
            clauses: vec![],
            incident: vec![vec![]; m],
            horizontal: vec![0; h * (w - 1)],
            vertical: vec![0; (h - 1) * w],
        };
        for v in 0..h * w {
            if s.clue[v] != 0 {
                s.terminals[s.clue[v] - 1].push(v);
            }
        }
        // Row-major cells, right edge then down edge. Border slots use one NoLine sentinel.
        for y in 0..h {
            for x in 0..w {
                let a = y * w + x;
                if x + 1 < w {
                    let e = s.edges.len();
                    s.edges.push((a, a + 1));
                    s.adjacent[a][1] = e;
                    s.adjacent[a + 1][3] = e;
                    s.horizontal[y * (w - 1) + x] = e;
                }
                if y + 1 < h {
                    let e = s.edges.len();
                    s.edges.push((a, a + w));
                    s.adjacent[a][2] = e;
                    s.adjacent[a + w][0] = e;
                    s.vertical[y * w + x] = e;
                }
            }
        }
        if !o.full_cover_exact {
            for y in 0..h - 1 {
                for x in 0..w - 1 {
                    let q = [s.he(y, x), s.ve(y, x), s.he(y + 1, x), s.ve(y, x + 1)];
                    for omit in 0..4 {
                        s.add_clause(
                            (0..4)
                                .filter(|&i| i != omit)
                                .map(|i| -(q[i] as i32 + 1))
                                .collect(),
                        );
                    }
                    let a = s.he(y, x);
                    let b = s.ve(y, x);
                    if s.clue[(y + 1) * w + x + 1] == 0 {
                        if y == h - 2 || x == w - 2 {
                            s.ban(&[a, b]);
                        } else {
                            let c = s.he(y + 1, x + 1);
                            let d = s.ve(y + 1, x + 1);
                            s.implies_pair(a, b, c);
                            s.implies_pair(a, b, d);
                        }
                    }
                    let b = s.ve(y, x + 1);
                    if s.clue[(y + 1) * w + x] == 0 {
                        if y == h - 2 || x == 0 {
                            s.ban(&[a, b]);
                        } else {
                            let c = s.he(y + 1, x - 1);
                            let d = s.ve(y + 1, x);
                            s.implies_pair(a, b, c);
                            s.implies_pair(a, b, d);
                        }
                    }
                }
            }
            if o.wedge && !o.full_cover {
                s.add_wedges();
            }
        }
        s
    }
    fn he(&self, y: usize, x: usize) -> usize {
        self.horizontal[y * (self.w - 1) + x]
    }
    fn ve(&self, y: usize, x: usize) -> usize {
        self.vertical[y * self.w + x]
    }
    fn between(&self, a: usize, b: usize) -> usize {
        if a.abs_diff(b) == 1 && a / self.w == b / self.w {
            self.he(a / self.w, a.min(b) % self.w)
        } else {
            self.ve(a.min(b) / self.w, a % self.w)
        }
    }
    fn add_clause(&mut self, c: Vec<i32>) {
        let k = self.clauses.len();
        for &v in &c {
            self.incident[v.unsigned_abs() as usize - 1].push(k);
        }
        self.clauses.push(c);
    }
    fn ban(&mut self, e: &[usize]) {
        self.add_clause(e.iter().map(|&i| -(i as i32 + 1)).collect());
    }
    fn implies_pair(&mut self, a: usize, b: usize, c: usize) {
        self.add_clause(vec![-(a as i32 + 1), -(b as i32 + 1), c as i32 + 1]);
    }
    fn add_wedges(&mut self) {
        let (h, w) = (self.h, self.w);
        let mut count = 0;
        for y in 0..h {
            for x in 0..w {
                for slot in 0..4 {
                    if (slot == 0 && y + 1 == h)
                        || (slot == 1 && y == 0)
                        || (slot == 2 && x == 0)
                        || (slot == 3 && x + 1 == w)
                    {
                        continue;
                    }
                    let mut limit = if slot < 2 { w - x } else { h - y };
                    if self.clue[y * w + x] == 0 {
                        'candidate: for k in 2..limit {
                            for j in 1..=k / 2 {
                                let (sy, sx) = match slot {
                                    0 => (y as isize + j as isize, (x + k - j) as isize),
                                    1 => (y as isize - j as isize, (x + k - j) as isize),
                                    2 => ((y + k - j) as isize, x as isize - j as isize),
                                    _ => ((y + k - j) as isize, (x + j) as isize),
                                };
                                if sy < 0 || sy >= h as isize || sx < 0 || sx >= w as isize {
                                    break;
                                }
                                if self.clue[sy as usize * w + sx as usize] != 0 {
                                    limit = k;
                                    break 'candidate;
                                }
                            }
                        }
                    }
                    for k in 2..limit {
                        let c = y * w + x;
                        let q = if slot < 2 { c + k } else { c + k * w };
                        let bend = |a: usize| match slot {
                            0 => a + w,
                            1 => a - w,
                            2 => a - 1,
                            _ => a + 1,
                        };
                        let mut es = vec![self.between(c, bend(c)), self.between(q, bend(q))];
                        for i in 0..k {
                            es.push(if slot < 2 {
                                self.he(y, x + i)
                            } else {
                                self.ve(y + i, x)
                            });
                        }
                        self.ban(&es);
                        count += 1;
                        if count == 50_000 {
                            return;
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Root {
    size: usize,
    ends: [usize; 2],
    clues: u8,
    tail: usize,
}
#[derive(Clone)]
enum Undo {
    Edge(usize),
    Atom(usize),
    LabelProof(usize, Rc<Vec<i32>>),
    Merge {
        child: usize,
        root: usize,
        old: Root,
    },
    Domain(usize, u64),
    Used(usize),
    Dependencies(usize),
}

struct Search<'a> {
    m: &'a Model,
    o: &'a Options,
    cdcl: bool,
    levels: Vec<usize>,
    reasons: Vec<AssignmentReason>,
    trail_lim: Vec<usize>,
    qhead: usize,
    clauses: Vec<Clause>,
    watches: Vec<Vec<usize>>,
    clause_increment: f64,
    seen: Vec<bool>,
    learnt_models: Vec<Vec<u8>>,
    aux_reason: Vec<usize>,
    label_proofs: Vec<Rc<Vec<i32>>>,
    assignment_pos: Vec<usize>,
    pending_native: Option<AssignmentReason>,
    segment_versions: Vec<usize>,
    segment_nodes: Vec<(usize, usize, usize)>,
    reason_stack: Vec<usize>,
    used_reason: Vec<usize>,
    label_no: Vec<u64>,
    label_yes: Vec<u64>,
    reason_store: Vec<i32>,
    reason_marks: Vec<usize>,
    pending_clause: Option<usize>,
    edge: Vec<u8>,
    degree: Vec<u8>,
    unknown: Vec<u8>,
    unknown_edges: usize,
    short_candidates: usize,
    root_checked: bool,
    must_use: Vec<bool>,
    parent: Vec<usize>,
    roots: Vec<Root>,
    next: Vec<usize>,
    domains: Vec<u64>,
    words: usize,
    trail: Vec<Undo>,
    assigned: Vec<usize>,
    queue: Vec<usize>,
    head: usize,
    queued: Vec<bool>,
    activity: Vec<f64>,
    increment: f64,
    heap: Vec<usize>,
    position: Vec<usize>,
    phase: Vec<u8>,
    witness: Vec<usize>,
    // Flat bitsets: no allocation on propagation/union. Level zero is implicit.
    dep_words: usize,
    edge_deps: Vec<u64>,
    edge_dep_len: Vec<usize>,
    root_deps: Vec<u64>,
    dep_trail: Vec<(usize, u64)>,
    reason: Vec<u64>,
    conflict_deps: Vec<u64>,
    level: usize,
    decision_edges: Vec<usize>,
    accumulated: Vec<u64>,
    jump_in_progress: bool,
    bump_seen: Vec<u64>,
    stats: Stats,
    next_restart: u64,
    restart_index: u64,
    deadline: Option<Instant>,
    cancel: Arc<AtomicBool>,
    total: Arc<AtomicUsize>,
    reach: Vec<u64>,
    reach_queue: Vec<usize>,
    reach_queued: Vec<bool>,
}
#[derive(Clone, Copy, PartialEq)]
enum Flow {
    Done,
    Stop,
    Restart,
    Conflict,
}

impl<'a> Search<'a> {
    fn new(
        m: &'a Model,
        o: &'a Options,
        deadline: Option<Instant>,
        cancel: Arc<AtomicBool>,
        total: Arc<AtomicUsize>,
    ) -> Self {
        let n = m.h * m.w;
        let ne = m.edges.len();
        let words = m.labels.max(1).div_ceil(64);
        let mut domains = vec![u64::MAX; n * words];
        for v in 0..n {
            for k in 0..words {
                domains[v * words + k] = if m.clue[v] != 0 {
                    if (m.clue[v] - 1) / 64 == k {
                        1 << ((m.clue[v] - 1) % 64)
                    } else {
                        0
                    }
                } else if k + 1 == words && m.labels.max(1) % 64 != 0 {
                    (1 << (m.labels.max(1) % 64)) - 1
                } else {
                    u64::MAX
                };
            }
        }
        let mut edge = vec![UNKNOWN; ne + 1];
        edge[ne] = NO;
        let search = Self {
            m,
            o,
            cdcl: false,
            levels: vec![0; ne],
            reasons: vec![AssignmentReason::Decision; ne],
            trail_lim: vec![],
            qhead: 0,
            clauses: vec![],
            watches: vec![vec![]; 2 * ne],
            clause_increment: 1.,
            seen: vec![false; ne],
            learnt_models: vec![],
            aux_reason: vec![],
            label_proofs: vec![Rc::new(vec![]); n * m.labels],
            assignment_pos: vec![NONE; ne],
            pending_native: None,
            segment_versions: vec![NONE; n],
            segment_nodes: vec![],
            reason_stack: vec![],
            used_reason: vec![NONE; n],
            label_no: vec![0; n * words],
            label_yes: vec![0; n * words],
            reason_store: vec![],
            reason_marks: vec![],
            pending_clause: None,
            edge,
            degree: vec![0; n],
            unknown_edges: ne,
            short_candidates: m.clue.iter().filter(|&&c| c == 0).count(),
            root_checked: false,
            must_use: vec![false; n],
            unknown: m
                .adjacent
                .iter()
                .map(|a| a.iter().filter(|&&e| e < ne).count() as u8)
                .collect(),
            parent: (0..n).collect(),
            roots: (0..n)
                .map(|v| Root {
                    size: 1,
                    ends: [v, if m.clue[v] == 0 { v } else { NONE }],
                    clues: if m.clue[v] == 0 { 0 } else { 1 },
                    tail: v,
                })
                .collect(),
            next: vec![NONE; n],
            domains,
            words,
            trail: vec![],
            assigned: vec![],
            queue: vec![],
            head: 0,
            queued: vec![false; n + m.clauses.len()],
            activity: vec![0.; ne],
            increment: 1.,
            heap: (0..ne).collect(),
            position: (0..ne).collect(),
            phase: vec![NO; ne],
            witness: vec![],
            dep_words: (ne + 1).div_ceil(64),
            edge_dep_len: vec![0; ne + 1],
            edge_deps: vec![0; (ne + 1) * (ne + 1).div_ceil(64)],
            root_deps: vec![0; n * (m.labels + 1) * (ne + 1).div_ceil(64)],
            dep_trail: vec![],
            reason: vec![0; (ne + 1).div_ceil(64)],
            conflict_deps: vec![0; (ne + 1).div_ceil(64)],
            level: 0,
            decision_edges: vec![NONE],
            accumulated: vec![0; (ne + 1) * (ne + 1).div_ceil(64)],
            jump_in_progress: false,
            bump_seen: vec![0; ne],
            stats: Stats::default(),
            next_restart: 100,
            restart_index: 1,
            deadline,
            cancel,
            total,
            reach: vec![0; n * words],
            reach_queue: vec![],
            reach_queued: vec![false; n],
        };
        search
    }
    #[inline]
    fn root(&self, mut v: usize) -> usize {
        while self.parent[v] != v {
            v = self.parent[v];
        }
        v
    }
    fn enqueue(&mut self, k: usize) {
        if !self.queued[k] {
            self.queued[k] = true;
            self.queue.push(k);
        }
    }
    fn changed(&mut self, e: usize) {
        let (a, b) = self.m.edges[e];
        self.enqueue(a);
        self.enqueue(b);
        if self.cdcl {
            return;
        }
        let n = self.degree.len();
        for j in 0..self.m.incident[e].len() {
            self.enqueue(n + self.m.incident[e][j]);
        }
    }
    fn clear_reason(&mut self) {
        self.reason.fill(0);
        self.aux_reason.clear();
    }
    fn reason_edge(&mut self, e: usize) {
        if self.cdcl {
            if e != self.m.edges.len() && self.levels[e] == 0 {
                return;
            }
            if e > self.m.edges.len() && self.edge[e] != UNKNOWN {
                if !self.aux_reason.contains(&e) {
                    self.aux_reason.push(e);
                }
            } else if e < self.m.edges.len() && self.edge[e] != UNKNOWN {
                self.reason[e / 64] |= 1 << (e % 64);
            }
            return;
        }
        if self.edge[e] != UNKNOWN {
            let end = (self.level / 64 + 1).min(self.edge_dep_len[e]);
            let start = e * self.dep_words;
            for (a, b) in self.reason[..end]
                .iter_mut()
                .zip(&self.edge_deps[start..start + end])
            {
                *a |= b;
            }
        }
    }
    fn reason_cell(&mut self, v: usize) {
        if self.cdcl && self.used_reason[v] != NONE {
            self.reason_edge(self.used_reason[v]);
        }
        for e in self.m.adjacent[v] {
            self.reason_edge(e);
        }
    }
    fn reason_segment(&mut self, r: usize) {
        let start = r * self.dep_words;
        let len = if self.cdcl {
            self.dep_words
        } else {
            self.level / 64 + 1
        };
        for (a, b) in self.reason[..len]
            .iter_mut()
            .zip(&self.root_deps[start..start + len])
        {
            *a |= b;
        }
    }
    fn label_start(&self, r: usize, label: usize) -> usize {
        (self.roots.len() + r * self.m.labels + label) * self.dep_words
    }
    fn reason_exclusion(&mut self, r: usize, label: usize) {
        if self.cdcl && self.o.label_literals {
            let e = self.label_atom(r, label);
            if self.edge[e] == NO {
                self.reason_edge(e);
            } else {
                for i in 0..self.label_proofs[r * self.m.labels + label].len() {
                    let lit = self.label_proofs[r * self.m.labels + label][i];
                    debug_assert_eq!(
                        self.edge[lit.unsigned_abs() as usize - 1],
                        if lit > 0 { LINE } else { NO }
                    );
                    self.reason_edge(lit.unsigned_abs() as usize - 1);
                }
            }
            return;
        }
        let start = self.label_start(r, label);
        let len = if self.cdcl {
            self.dep_words
        } else {
            self.level / 64 + 1
        };
        for (a, b) in self.reason[..len]
            .iter_mut()
            .zip(&self.root_deps[start..start + len])
        {
            *a |= b;
        }
    }
    fn reason_root(&mut self, r: usize) {
        self.reason_segment(r);
        if self.roots[r].clues > 0 {
            return;
        }
        for label in 0..self.m.labels {
            if self.domains[r * self.words + label / 64] & (1 << (label % 64)) == 0 {
                self.reason_exclusion(r, label);
            }
        }
    }
    fn reason_disjoint(&mut self, a: usize, b: usize) {
        self.clear_reason();
        self.reason_segment(a);
        self.reason_segment(b);
        for label in 0..self.m.labels {
            let r = if self.domains[a * self.words + label / 64] & (1 << (label % 64)) == 0 {
                a
            } else {
                b
            };
            self.reason_exclusion(r, label);
        }
    }
    fn set_dependency(&mut self, j: usize, new: u64) {
        let old = self.root_deps[j];
        if old != new {
            self.dep_trail.push((j, old));
            self.root_deps[j] = new;
        }
    }
    fn save_label_reason(&mut self, r: usize, label: usize) {
        if self.cdcl && self.o.label_literals {
            let i = r * self.m.labels + label;
            let why = self.reason_literals();
            let old = std::mem::replace(&mut self.label_proofs[i], Rc::new(why));
            self.trail.push(Undo::LabelProof(i, old));
            return;
        }
        let start = self.label_start(r, label);
        self.trail.push(Undo::Dependencies(self.dep_trail.len()));
        for k in 0..(if self.cdcl {
            self.dep_words
        } else {
            self.level / 64 + 1
        }) {
            self.set_dependency(start + k, self.reason[k]);
        }
    }
    // The two active endpoints and every unused intervening cell prove visibility.
    fn shortcut_reason(&mut self, a: usize, b: usize) {
        self.clear_reason();
        self.reason_segment(self.root(a));
        self.reason_segment(self.root(b));
        let stride = if a / self.m.w == b / self.m.w {
            1
        } else {
            self.m.w
        };
        if a.abs_diff(b) == stride {
            self.reason_edge(self.m.between(a, b));
        }
        for v in (a.min(b)..=a.max(b)).step_by(stride) {
            self.reason_cell(v);
        }
    }
    fn all_reason(&mut self) {
        self.clear_reason();
        if self.cdcl {
            for i in 0..self.assigned.len() {
                self.reason_edge(self.assigned[i]);
            }
        } else {
            for k in 1..=self.level {
                self.reason[k / 64] |= 1 << (k % 64);
            }
        }
    }
    fn fail_cell(&mut self, v: usize) -> bool {
        self.reason_cell(v);
        if self.cdcl {
            return false;
        }
        self.witness.extend(
            self.m.adjacent[v]
                .iter()
                .copied()
                .filter(|&e| e < self.m.edges.len()),
        );
        false
    }
    fn witness_segment(&mut self, r: usize) {
        if self.cdcl {
            return;
        }
        let mut v = r;
        loop {
            for e in self.m.adjacent[v] {
                if e < self.m.edges.len() {
                    self.witness.push(e);
                }
            }
            if self.next[v] == NONE {
                break;
            }
            v = self.next[v];
        }
    }
    #[inline]
    fn disjoint(&self, a: usize, b: usize) -> bool {
        !(0..self.words)
            .any(|k| self.domains[a * self.words + k] & self.domains[b * self.words + k] != 0)
    }
    fn assign(&mut self, e: usize, value: u8) -> bool {
        if self.cdcl && e > self.m.edges.len() {
            return self.assign_atom(e, value);
        }
        if self.edge[e] != UNKNOWN {
            if self.edge[e] != value {
                self.reason_edge(e);
                self.witness.push(e);
                return false;
            }
            return true;
        }
        if self.cdcl {
            self.record_reason(e);
        }
        self.unknown_edges -= 1;
        self.edge[e] = value;
        self.phase[e] = value;
        self.trail.push(Undo::Edge(e));
        if !self.cdcl {
            let len = self.level / 64 + 1;
            self.edge_deps[e * self.dep_words..e * self.dep_words + len]
                .copy_from_slice(&self.reason[..len]);
            self.edge_dep_len[e] = len;
        }
        self.assigned.push(e);
        self.stats.propagations += 1;
        let (a, b) = self.m.edges[e];
        self.unknown[a] -= 1;
        self.unknown[b] -= 1;
        if value == LINE {
            for v in [a, b] {
                if self.m.clue[v] == 0 && self.degree[v] == 0 && !self.must_use[v] {
                    self.short_candidates -= 1;
                }
            }
            self.degree[a] += 1;
            self.degree[b] += 1;
            let mut ra = self.root(a);
            let mut rb = self.root(b);
            if ra == rb || self.disjoint(ra, rb) {
                if ra == rb {
                    self.reason_segment(ra);
                    if self.cdcl {
                        self.reason_edge(e);
                    }
                } else {
                    self.reason_disjoint(ra, rb);
                    self.reason_edge(e);
                }
                self.witness.push(e);
                self.witness_segment(ra);
                if ra != rb {
                    self.witness_segment(rb);
                }
                return false;
            }
            if self.roots[ra].size < self.roots[rb].size {
                std::mem::swap(&mut ra, &mut rb);
            }
            self.trail.push(Undo::Merge {
                child: rb,
                root: ra,
                old: self.roots[ra],
            });
            if self.cdcl {
                let node = self.segment_nodes.len();
                self.segment_nodes
                    .push((self.segment_versions[ra], self.segment_versions[rb], e));
                self.segment_versions[ra] = node;
            }
            let mut ends = [NONE; 2];
            let mut i = 0;
            for (r, v) in [(self.root(a), a), (self.root(b), b)] {
                let mut used = false;
                for ep in self.roots[r].ends {
                    if ep == v && !used {
                        used = true;
                    } else if ep != NONE {
                        if i == 2 {
                            return self.fail_cell(v);
                        }
                        ends[i] = ep;
                        i += 1;
                    }
                }
                if !used {
                    return self.fail_cell(v);
                }
            }
            self.trail.push(Undo::Dependencies(self.dep_trail.len()));
            for k in 0..(if self.cdcl {
                self.dep_words
            } else {
                self.level / 64 + 1
            }) {
                let j = ra * self.dep_words + k;
                self.set_dependency(
                    j,
                    self.root_deps[j]
                        | self.root_deps[rb * self.dep_words + k]
                        | if self.cdcl {
                            if self.levels[e] > 0 && k == e / 64 {
                                1 << (e % 64)
                            } else {
                                0
                            }
                        } else {
                            self.reason[k]
                        },
                );
            }
            for word in 0..self.words {
                let mut lost =
                    self.domains[ra * self.words + word] & !self.domains[rb * self.words + word];
                while lost != 0 {
                    let label = word * 64 + lost.trailing_zeros() as usize;
                    lost &= lost - 1;
                    if self.cdcl && self.o.label_literals {
                        let a = ra * self.m.labels + label;
                        let b = rb * self.m.labels + label;
                        let proof = self.label_proofs[b].clone();
                        let old = std::mem::replace(&mut self.label_proofs[a], proof);
                        self.trail.push(Undo::LabelProof(a, old));
                        continue;
                    }
                    let a = self.label_start(ra, label);
                    let b = self.label_start(rb, label);
                    for k in 0..(if self.cdcl {
                        self.dep_words
                    } else {
                        self.level / 64 + 1
                    }) {
                        self.set_dependency(a + k, self.root_deps[b + k]);
                    }
                }
            }
            self.parent[rb] = ra;
            self.next[self.roots[ra].tail] = rb;
            self.roots[ra].tail = self.roots[rb].tail;
            self.roots[ra].size += self.roots[rb].size;
            self.roots[ra].ends = ends;
            self.roots[ra].clues += self.roots[rb].clues;
            let mut domain_changed = false;
            for k in 0..self.words {
                let j = ra * self.words + k;
                let old = self.domains[j];
                let new = old & self.domains[rb * self.words + k];
                if old != new {
                    domain_changed = true;
                    self.trail.push(Undo::Domain(j, old));
                    self.domains[j] = new;
                }
            }
            for ep in ends {
                if ep != NONE {
                    self.enqueue(ep);
                }
            }
            // Root identity changes only for the smaller component. The larger
            // component needs revisiting only when its label domain shrinks.
            self.enqueue_segment(if domain_changed { ra } else { rb });
        }
        self.changed(e);
        true
    }
    fn cell(&mut self, v: usize) -> bool {
        if self.cdcl && self.o.label_literals && !self.propagate_labels(v) {
            return false;
        }
        if self.o.order == Order::Activity && self.active(v) {
            for e in self.m.adjacent[v] {
                if self.edge[e] == UNKNOWN {
                    self.heap_insert(e);
                }
            }
        }
        let d = self.degree[v];
        let u = self.unknown[v];
        let required = if self.m.clue[v] != 0 {
            1
        } else if self.o.full_cover || d > 0 || self.must_use[v] {
            2
        } else {
            0
        };
        if d > required || d + u < required {
            self.clear_reason();
            return self.fail_cell(v);
        }
        let force = if d == required && required > 0 {
            NO
        } else if d + u == required && required > 0 {
            LINE
        } else if required == 0 && u < 2 {
            NO
        } else {
            UNKNOWN
        };
        let adj = self.m.adjacent[v];
        if force != UNKNOWN {
            for e in adj {
                if self.edge[e] == UNKNOWN {
                    self.clear_reason();
                    self.reason_cell(v);
                    if !self.assign(e, force) {
                        return false;
                    }
                }
            }
        } else {
            for e in adj {
                if self.edge[e] == UNKNOWN {
                    let (a, b) = self.m.edges[e];
                    let ra = self.root(a);
                    let rb = self.root(b);
                    if ra == rb || self.disjoint(ra, rb) {
                        self.clear_reason();
                        if ra == rb {
                            self.reason_segment(ra);
                        } else {
                            self.reason_disjoint(ra, rb);
                        }
                        if !self.assign(e, NO) {
                            return false;
                        }
                    } else if self.o.shortcuts
                        && !self.o.full_cover
                        && self.active(a)
                        && self.active(b)
                        && self.singleton(ra).is_some()
                        && self.singleton(ra) == self.singleton(rb)
                    {
                        self.clear_reason();
                        self.reason_root(ra);
                        self.reason_root(rb);
                        self.reason_cell(a);
                        self.reason_cell(b);
                        if !self.assign(e, LINE) {
                            return false;
                        }
                    }
                }
            }
        }
        if self.o.shortcuts && !self.o.full_cover && self.active(v) {
            for e in adj {
                if e < self.m.edges.len() && self.edge[e] == NO {
                    let (a, b) = self.m.edges[e];
                    let u = if a == v { b } else { a };
                    if self.active(u) && !self.different(v, u) {
                        return false;
                    }
                }
            }
        }
        if self.o.shortcuts && !self.o.full_cover && !self.shortcut_cell(v) {
            return false;
        }
        true
    }
    fn clause(&mut self, c: usize) -> bool {
        let mut last = 0;
        let mut unknown = 0;
        for &lit in &self.m.clauses[c] {
            let e = lit.unsigned_abs() as usize - 1;
            let s = self.edge[e];
            if s == UNKNOWN {
                unknown += 1;
                last = lit;
            } else if (s == LINE) == (lit > 0) {
                return true;
            }
        }
        if unknown <= 1 {
            self.clear_reason();
            for i in 0..self.m.clauses[c].len() {
                self.reason_edge(self.m.clauses[c][i].unsigned_abs() as usize - 1);
            }
        }
        if unknown == 0 {
            for &lit in &self.m.clauses[c] {
                self.witness.push(lit.unsigned_abs() as usize - 1);
            }
            return false;
        }
        if unknown == 1 {
            self.assign(
                last.unsigned_abs() as usize - 1,
                if last > 0 { LINE } else { NO },
            )
        } else {
            true
        }
    }
    fn same_path(&self, a: usize, b: usize) -> bool {
        let ra = self.root(a);
        let rb = self.root(b);
        ra == rb || (self.roots[ra].clues > 0 && self.roots[rb].clues > 0 && !self.disjoint(ra, rb))
    }
    fn active(&self, v: usize) -> bool {
        self.degree[v] > 0 || self.m.clue[v] != 0 || self.must_use[v]
    }
    fn enqueue_segment(&mut self, r: usize) {
        let mut v = r;
        loop {
            self.enqueue(v);
            let n = self.next[v];
            if n == NONE {
                break;
            }
            v = n;
        }
    }
    fn singleton(&self, r: usize) -> Option<(usize, u64)> {
        let mut answer = None;
        for k in 0..self.words {
            let d = self.domains[r * self.words + k];
            if d == 0 {
                continue;
            }
            if d.count_ones() != 1 || answer.is_some() {
                return None;
            }
            answer = Some((k, d));
        }
        answer
    }
    fn remove_label(&mut self, r: usize, k: usize, bit: u64) -> bool {
        let j = r * self.words + k;
        let old = self.domains[j];
        if old & bit == 0 {
            return true;
        }
        self.save_label_reason(r, k * 64 + bit.trailing_zeros() as usize);
        self.trail.push(Undo::Domain(j, old));
        self.domains[j] = old & !bit;
        if (0..self.words).all(|k| self.domains[r * self.words + k] == 0) {
            if self.cdcl && self.o.label_literals && !self.active(r) && self.roots[r].size == 1 {
                self.enqueue(r);
                return true;
            }
            self.reason_root(r);
            self.witness_segment(r);
            return self.fail_cell(r);
        }
        self.enqueue_segment(r);
        true
    }
    fn different(&mut self, a: usize, b: usize) -> bool {
        let ra = self.root(a);
        let rb = self.root(b);
        if ra != rb
            && (self.disjoint(ra, rb)
                || (self.singleton(ra).is_none() && self.singleton(rb).is_none()))
        {
            return true;
        }
        self.shortcut_reason(a, b);
        if ra == rb {
            self.witness_segment(ra);
            return self.fail_cell(a);
        }
        if let Some((k, bit)) = self.singleton(ra) {
            self.reason_root(ra);
            if !self.remove_label(rb, k, bit) {
                self.witness_segment(ra);
                return false;
            }
        }
        if let Some((k, bit)) = self.singleton(rb) {
            self.shortcut_reason(a, b);
            self.reason_root(rb);
            if !self.remove_label(ra, k, bit) {
                self.witness_segment(rb);
                return false;
            }
        }
        true
    }
    fn visible(&self, v: usize, step: isize, distance: usize) -> Option<(usize, usize)> {
        let mut u = v;
        for d in 1..=distance {
            u = (u as isize + step) as usize;
            if self.active(u) {
                return Some((u, d));
            }
            if self.unknown[u] != 0 {
                return None;
            }
        }
        None
    }
    fn shortcut_cell(&mut self, v: usize) -> bool {
        if !self.active(v) && self.unknown[v] != 0 {
            return true;
        }
        let y = v / self.m.w;
        let x = v % self.m.w;
        for (stride, before, after) in [(1, x, self.m.w - 1 - x), (self.m.w, y, self.m.h - 1 - y)] {
            let a = self.visible(v, -(stride as isize), before);
            let b = self.visible(v, stride as isize, after);
            if self.active(v) {
                // Adjacent active cells are handled in cell(), including the
                // unknown-edge unit case. Here only gaps of unused cells matter.
                for (u, d) in [a, b].into_iter().flatten() {
                    if d > 1 && !self.different(v, u) {
                        return false;
                    }
                }
            } else if self.unknown[v] == 0 {
                if let (Some((a, _)), Some((b, _))) = (a, b) {
                    if !self.different(a, b) {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn diagonal(&mut self) -> bool {
        self.all_reason();
        for y in 0..self.m.h - 1 {
            for x in 0..self.m.w - 1 {
                for dy in 0..2 {
                    for dx in 0..2 {
                        let u = (y + dy) * self.m.w + x + dx;
                        if self.degree[u] != 0 || self.unknown[u] != 0 {
                            continue;
                        }
                        let a = (y + 1 - dy) * self.m.w + x + dx;
                        let b = (y + dy) * self.m.w + x + 1 - dx;
                        if !self.active(a) || !self.active(b) || !self.same_path(a, b) {
                            continue;
                        }
                        let c = (y + 1 - dy) * self.m.w + x + 1 - dx;
                        for e in [self.m.between(a, c), self.m.between(b, c)] {
                            if !self.assign(e, LINE) {
                                return false;
                            }
                        }
                    }
                }
            }
        }
        true
    }
    fn connectivity(&mut self) -> bool {
        if !self.bridges() {
            return false;
        }
        if !self.matching() {
            return false;
        }
        self.reach.fill(0);
        self.reach_queue.clear();
        self.reach_queued.fill(false);
        for label in 0..self.m.labels {
            let v = self.m.terminals[label][0];
            self.reach[v * self.words + label / 64] |= 1 << (label % 64);
            if !self.reach_queued[v] {
                self.reach_queued[v] = true;
                self.reach_queue.push(v);
            }
        }
        let mut head = 0;
        while head < self.reach_queue.len() {
            let a = self.reach_queue[head];
            head += 1;
            self.reach_queued[a] = false;
            for e in self.m.adjacent[a] {
                if self.edge[e] == NO {
                    continue;
                }
                let (u, v) = self.m.edges[e];
                let b = if u == a { v } else { u };
                let rb = self.root(b);
                let mut changed = false;
                for k in 0..self.words {
                    let j = b * self.words + k;
                    let new = self.reach[j]
                        | (self.reach[a * self.words + k] & self.domains[rb * self.words + k]);
                    if new != self.reach[j] {
                        self.reach[j] = new;
                        changed = true;
                    }
                }
                if changed && !self.reach_queued[b] {
                    self.reach_queued[b] = true;
                    self.reach_queue.push(b);
                }
            }
        }
        for label in 0..self.m.labels {
            let b = self.m.terminals[label][1];
            if self.reach[b * self.words + label / 64] & (1 << (label % 64)) == 0 {
                for e in 0..self.m.edges.len() {
                    let (a, b) = self.m.edges[e];
                    let bit = 1 << (label % 64);
                    let k = label / 64;
                    if self.edge[e] == NO
                        && (self.reach[a * self.words + k] & bit != 0)
                            != (self.reach[b * self.words + k] & bit != 0)
                    {
                        self.witness.push(e);
                    }
                }
                return self.fail_cell(b);
            }
        }
        for r in 0..self.roots.len() {
            if self.parent[r] != r {
                continue;
            }
            let mut nonempty = false;
            let mut changed = false;
            for k in 0..self.words {
                let j = r * self.words + k;
                let old = self.domains[j];
                let new = old & self.reach[j];
                if new != old {
                    self.trail.push(Undo::Domain(j, old));
                    self.domains[j] = new;
                    changed = true;
                }
                nonempty |= new != 0;
            }
            if !nonempty && (self.o.full_cover || self.active(r)) {
                return self.fail_cell(r);
            }
            if changed {
                self.enqueue_segment(r);
            }
        }
        true
    }
    fn matching(&mut self) -> bool {
        let n = self.degree.len();
        let (source, sink, ss, tt) = (n, n + 1, n + 2, n + 3);
        let mut f = crate::flow::Flow::new(n + 4);
        let mut balance = vec![0i32; n + 2];
        for v in 0..n {
            let target = if self.m.clue[v] != 0 { 1 } else { 2 };
            let upper = target - self.degree[v] as i32;
            if upper < 0 {
                return self.fail_cell(v);
            }
            let lower = if self.o.full_cover || self.active(v) {
                upper
            } else {
                0
            };
            let (a, b) = if (v / self.m.w + v % self.m.w) % 2 == 0 {
                (source, v)
            } else {
                (v, sink)
            };
            f.add(a, b, upper - lower);
            balance[a] -= lower;
            balance[b] += lower;
        }
        let mut arcs = vec![];
        for e in 0..self.m.edges.len() {
            if self.edge[e] == UNKNOWN {
                let (mut a, mut b) = self.m.edges[e];
                if (a / self.m.w + a % self.m.w) % 2 != 0 {
                    std::mem::swap(&mut a, &mut b);
                }
                let arc = f.add(a, b, 1);
                arcs.push((e, arc, a, b));
            }
        }
        f.add(sink, source, (4 * n) as i32);
        let mut required = 0;
        for (v, &b) in balance.iter().enumerate() {
            if b > 0 {
                f.add(ss, v, b);
                required += b;
            } else if b < 0 {
                f.add(v, tt, -b);
            }
        }
        if f.max_flow(ss, tt) != required {
            // All assigned grid edges determine this infeasible degree relaxation.
            self.witness.extend(self.assigned.iter().copied());
            return false;
        }
        let components = f.components(n + 2);
        for (e, arc, a, b) in arcs {
            if components[a] != components[b] {
                if !self.assign(e, if f.used(arc) { LINE } else { NO }) {
                    return false;
                }
            }
        }
        true
    }
    fn bridges(&mut self) -> bool {
        let n = self.degree.len();
        let mut disc = vec![0; n];
        let mut low = vec![0; n];
        let mut parity = vec![0u64; n * self.words];
        let mut clock = 0;
        let mut forced = vec![];
        for v in 0..n {
            if disc[v] == 0 {
                if !self.bridge_visit(
                    v,
                    NONE,
                    &mut clock,
                    &mut disc,
                    &mut low,
                    &mut parity,
                    &mut forced,
                ) {
                    return false;
                }
                if (0..self.words).any(|k| parity[v * self.words + k] != 0) {
                    return self.fail_cell(v);
                }
            }
        }
        for (e, s) in forced {
            if !self.assign(e, s) {
                return false;
            }
        }
        true
    }
    #[allow(clippy::too_many_arguments)]
    fn bridge_visit(
        &mut self,
        v: usize,
        parent: usize,
        clock: &mut usize,
        disc: &mut [usize],
        low: &mut [usize],
        parity: &mut [u64],
        forced: &mut Vec<(usize, u8)>,
    ) -> bool {
        *clock += 1;
        disc[v] = *clock;
        low[v] = *clock;
        if self.m.clue[v] != 0 {
            let label = self.m.clue[v] - 1;
            parity[v * self.words + label / 64] = 1 << (label % 64);
        }
        for e in self.m.adjacent[v] {
            if self.edge[e] == NO || e == parent {
                continue;
            }
            let (a, b) = self.m.edges[e];
            let u = if a == v { b } else { a };
            if disc[u] == 0 {
                if !self.bridge_visit(u, e, clock, disc, low, parity, forced) {
                    return false;
                }
                low[v] = low[v].min(low[u]);
                if low[u] >= disc[v] {
                    let odd: u32 = (0..self.words)
                        .map(|k| parity[u * self.words + k].count_ones())
                        .sum();
                    if odd > 1 {
                        return self.fail_cell(v);
                    }
                    if odd == 1 {
                        if !self.must_use[v] {
                            self.trail.push(Undo::Used(v));
                            self.must_use[v] = true;
                            if self.m.clue[v] == 0 && self.degree[v] == 0 {
                                self.short_candidates -= 1;
                            }
                            self.enqueue(v);
                        }
                        let r = self.root(v);
                        let mut any = false;
                        let mut changed = false;
                        for k in 0..self.words {
                            let j = r * self.words + k;
                            let old = self.domains[j];
                            let new = old & parity[u * self.words + k];
                            if old != new {
                                self.trail.push(Undo::Domain(j, old));
                                self.domains[j] = new;
                                changed = true;
                            }
                            any |= new != 0;
                        }
                        if !any {
                            self.witness_segment(r);
                            return self.fail_cell(v);
                        }
                        if changed {
                            self.enqueue_segment(r);
                        }
                    }
                }
                if low[u] > disc[v] {
                    let odd: u32 = (0..self.words)
                        .map(|k| parity[u * self.words + k].count_ones())
                        .sum();
                    if odd > 1 {
                        self.witness.push(e);
                        return self.fail_cell(u);
                    }
                    forced.push((e, if odd == 1 { LINE } else { NO }));
                }
                for k in 0..self.words {
                    parity[v * self.words + k] ^= parity[u * self.words + k];
                }
            } else {
                low[v] = low[v].min(disc[u]);
            }
        }
        true
    }
    fn propagate(&mut self) -> bool {
        loop {
            if self.cdcl && !self.o.native_first && !self.propagate_one_watch() {
                return false;
            }
            while self.head < self.queue.len() {
                let k = self.queue[self.head];
                self.head += 1;
                self.queued[k] = false;
                if k < self.degree.len() {
                    if !self.cell(k) {
                        return false;
                    }
                } else if !self.clause(k - self.degree.len()) {
                    return false;
                }
            }
            self.queue.clear();
            self.head = 0;
            if self.cdcl && self.o.native_first && !self.propagate_one_watch() {
                return false;
            }
            if self.o.short_only && self.short_candidates == 0 {
                self.clear_reason();
                for v in 0..self.degree.len() {
                    if self.m.clue[v] == 0 {
                        self.fail_cell(v);
                    }
                }
                return false;
            }
            if !self.o.full_cover && self.o.diag && !self.diagonal() {
                return false;
            }
            // Expensive graph/flow preprocessing runs only at initialization.
            // Search propagation itself is entirely driven by affected cells.
            if !self.root_checked {
                self.root_checked = true;
                if !self.connectivity() {
                    return false;
                }
            }
            if self.cdcl && self.queue.is_empty() {
                self.skip_empty_watches();
            }
            if self.queue.is_empty() && (!self.cdcl || self.qhead == self.assigned.len()) {
                return true;
            }
        }
    }
    fn undo(&mut self, mark: usize) {
        for &k in &self.queue {
            self.queued[k] = false;
        }
        self.queue.clear();
        self.head = 0;
        self.witness.clear();
        while self.trail.len() > mark {
            match self.trail.pop().unwrap() {
                Undo::LabelProof(i, old) => self.label_proofs[i] = old,
                Undo::Atom(e) => {
                    let atom = e - self.m.edges.len() - 1;
                    let cell = atom / self.m.labels;
                    let label = atom % self.m.labels;
                    let index = cell * self.words + label / 64;
                    let mask = !(1 << (label % 64));
                    if self.edge[e] == LINE {
                        self.label_yes[index] &= mask;
                    } else {
                        self.label_no[index] &= mask;
                    }
                    self.edge[e] = UNKNOWN;
                    self.reasons[e] = AssignmentReason::Decision;
                    self.assigned.pop();
                    self.reason_store.truncate(self.reason_marks.pop().unwrap());
                }
                Undo::Edge(e) => {
                    let (a, b) = self.m.edges[e];
                    if self.edge[e] == LINE {
                        self.degree[a] -= 1;
                        self.degree[b] -= 1;
                        for v in [a, b] {
                            if self.m.clue[v] == 0 && self.degree[v] == 0 && !self.must_use[v] {
                                self.short_candidates += 1;
                            }
                        }
                    }
                    self.unknown_edges += 1;
                    self.unknown[a] += 1;
                    self.unknown[b] += 1;
                    self.edge[e] = UNKNOWN;
                    self.assigned.pop();
                    if self.cdcl {
                        self.reasons[e] = AssignmentReason::Decision;
                        self.reason_store.truncate(self.reason_marks.pop().unwrap());
                    }
                    self.heap_insert(e);
                }
                Undo::Merge { child, root, old } => {
                    if self.cdcl {
                        let node = self.segment_nodes.pop().unwrap();
                        debug_assert_eq!(self.segment_versions[root], self.segment_nodes.len());
                        self.segment_versions[root] = node.0;
                    }
                    self.parent[child] = child;
                    self.next[old.tail] = NONE;
                    self.roots[root] = old;
                }
                Undo::Domain(k, old) => self.domains[k] = old,
                Undo::Dependencies(mark) => {
                    while self.dep_trail.len() > mark {
                        let (k, old) = self.dep_trail.pop().unwrap();
                        self.root_deps[k] = old;
                    }
                }
                Undo::Used(v) => {
                    self.must_use[v] = false;
                    self.used_reason[v] = NONE;
                    if self.m.clue[v] == 0 && self.degree[v] == 0 {
                        self.short_candidates += 1;
                    }
                }
            }
        }
        self.qhead = self.qhead.min(self.assigned.len());
    }
    fn better(&self, a: usize, b: usize) -> bool {
        self.activity[a] > self.activity[b] || (self.activity[a] == self.activity[b] && a < b)
    }
    fn heap_up(&mut self, mut i: usize) {
        while i > 0 {
            let p = (i - 1) / 2;
            if !self.better(self.heap[i], self.heap[p]) {
                break;
            }
            self.heap.swap(i, p);
            self.position[self.heap[i]] = i;
            self.position[self.heap[p]] = p;
            i = p;
        }
    }
    fn heap_insert(&mut self, e: usize) {
        if self.position[e] == NONE {
            self.position[e] = self.heap.len();
            self.heap.push(e);
            self.heap_up(self.heap.len() - 1);
        }
    }
    fn heap_pop(&mut self) {
        let e = self.heap[0];
        let last = self.heap.pop().unwrap();
        self.position[e] = NONE;
        if self.heap.is_empty() {
            return;
        }
        self.heap[0] = last;
        self.position[last] = 0;
        let mut i = 0;
        loop {
            let l = 2 * i + 1;
            if l >= self.heap.len() {
                break;
            }
            let r = l + 1;
            let j = if r < self.heap.len() && self.better(self.heap[r], self.heap[l]) {
                r
            } else {
                l
            };
            if !self.better(self.heap[j], self.heap[i]) {
                break;
            }
            self.heap.swap(i, j);
            self.position[self.heap[i]] = i;
            self.position[self.heap[j]] = j;
            i = j;
        }
    }
    fn choose(&mut self) -> Option<usize> {
        if self.unknown_edges == 0 {
            return None;
        }
        if self.o.order == Order::Static {
            return (0..self.m.edges.len()).find(|&e| self.edge[e] == UNKNOWN);
        }
        while let Some(&e) = self.heap.first() {
            let (a, b) = self.m.edges[e];
            if self.edge[e] == UNKNOWN
                && ((self.cdcl && !self.o.active_edges) || self.active(a) || self.active(b))
            {
                return Some(e);
            }
            self.heap_pop();
        }
        // No unresolved path endpoint remains. All remaining unknown cells
        // must be unused (otherwise they form a clue-free path or cycle).
        // Retaining ordinary decisions here keeps the same leaf/undo machinery.
        (0..self.m.edges.len()).find(|&e| self.edge[e] == UNKNOWN)
    }
    fn bump(&mut self, e: usize) {
        self.activity[e] += self.increment;
        let p = self.position[e];
        if p != NONE {
            self.heap_up(p);
        }
    }
    fn conflict(&mut self) -> Flow {
        self.stats.conflicts += 1;
        self.jump_in_progress = false;
        self.conflict_deps.copy_from_slice(&self.reason);
        if self.o.order == Order::Activity {
            let stamp = self.stats.conflicts;
            // Include every decision in C, even if absent from the local witness.
            for word in 0..(if self.cdcl {
                self.dep_words
            } else {
                self.level / 64 + 1
            }) {
                let mut bits = self.conflict_deps[word];
                while bits != 0 {
                    let l = word * 64 + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    debug_assert!(l > 0 && l <= self.level);
                    let e = self.decision_edges[l];
                    self.bump_seen[e] = stamp;
                    self.bump(e);
                }
            }
            // Local participating edges also receive a single bump. Avoid the
            // old expensive expansion to all incident edges of an implication cone.
            for i in 0..self.witness.len() {
                let e = self.witness[i];
                if self.bump_seen[e] != stamp {
                    self.bump_seen[e] = stamp;
                    self.bump(e);
                }
            }
            self.increment /= 0.95;
            if self.increment > 1e100 {
                for a in &mut self.activity {
                    *a *= 1e-100;
                }
                self.increment *= 1e-100;
            }
        }
        self.witness.clear();
        if self.o.restarts
            && self.restart_index <= 12
            && self.total.load(Ordering::Relaxed) == 0
            && self.stats.conflicts >= self.next_restart
        {
            Flow::Restart
        } else {
            Flow::Conflict
        }
    }
    fn interrupted(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.deadline.is_some_and(|t| Instant::now() >= t)
    }
    fn dfs(&mut self) -> Flow {
        if self.stats.decisions & 255 == 0 && self.interrupted() {
            return Flow::Stop;
        }
        let e = match self.choose() {
            Some(e) => e,
            None => {
                // A finite acyclic degree-1/2 component must end at two clues.
                debug_assert!((0..self.roots.len()).all(|v| self.parent[v] != v
                    || self.roots[v].size == 1
                    || self.roots[v].clues == 2));
                self.stats.solutions += 1;
                let old = self.total.fetch_add(1, Ordering::Relaxed);
                if old + 1 >= self.o.max_solutions {
                    self.cancel.store(true, Ordering::Relaxed);
                    return Flow::Stop;
                }
                return Flow::Done;
            }
        };
        self.stats.decisions += 1;
        let mark = self.trail.len();
        let phase = match self.o.phase {
            Phase::Line => LINE,
            Phase::NoLine => NO,
            Phase::Saved => self.phase[e],
        };
        self.level += 1;
        self.stats.maximum_depth = self.stats.maximum_depth.max(self.level);
        let level = self.level;
        self.decision_edges.push(e);
        let accumulated_start = level * self.dep_words;
        let mut found = false;
        let mut result = Flow::Done;
        for (branch, value) in [phase, 3 - phase].into_iter().enumerate() {
            self.clear_reason();
            self.reason[level / 64] = 1 << (level % 64);
            let flow = if self.assign(e, value) && self.propagate() {
                self.dfs()
            } else {
                self.conflict()
            };
            self.undo(mark);
            if flow == Flow::Stop || flow == Flow::Restart {
                result = flow;
                break;
            }
            if flow == Flow::Done {
                found = true;
                continue;
            }
            if !self.o.backjump {
                continue;
            }
            if self.conflict_deps[level / 64] & (1 << (level % 64)) == 0 {
                if !self.jump_in_progress {
                    self.stats.backjumps += 1;
                }
                self.jump_in_progress = true;
                self.stats.skipped_levels += 1;
                result = if found { Flow::Done } else { Flow::Conflict };
                break;
            }
            if branch == 0 {
                let len = level / 64 + 1;
                self.accumulated[accumulated_start..accumulated_start + len]
                    .copy_from_slice(&self.conflict_deps[..len]);
                self.accumulated[accumulated_start + level / 64] &= !(1 << (level % 64));
            } else if !found {
                for k in 0..(if self.cdcl {
                    self.dep_words
                } else {
                    self.level / 64 + 1
                }) {
                    self.conflict_deps[k] |= self.accumulated[accumulated_start + k];
                }
                self.conflict_deps[level / 64] &= !(1 << (level % 64));
                self.jump_in_progress = false;
                result = Flow::Conflict;
            }
        }
        self.level -= 1;
        self.decision_edges.pop();
        result
    }
    fn initialize(&mut self, fixed: &[(usize, u8)]) -> bool {
        if self.m.terminals.iter().any(|t| t.len() != 2) {
            return false;
        }
        self.root_checked = false;
        self.clear_reason();
        for v in 0..self.degree.len() {
            self.enqueue(v);
        }
        for &(e, value) in fixed {
            if !self.assign(e, value) {
                return false;
            }
        }
        self.propagate()
    }
    fn run(mut self, fixed: &[(usize, u8)]) -> Stats {
        if self.o.backjump {
            return self.run_cdcl(fixed);
        }
        if !self.initialize(fixed) {
            self.stats.conflicts += 1;
            self.stats.complete = true;
            return self.stats;
        }
        let mark = self.trail.len();
        loop {
            match self.dfs() {
                Flow::Done | Flow::Conflict => {
                    self.stats.complete = true;
                    break;
                }
                Flow::Stop => break,
                Flow::Restart => {
                    self.undo(mark);
                    self.stats.restarts += 1;
                    self.restart_index += 1;
                    self.next_restart = self.stats.conflicts
                        + 100 * luby(self.restart_index) * (1 << self.stats.restarts.min(12));
                }
            }
        }
        self.stats
    }
}
fn luby(mut i: u64) -> u64 {
    let mut k = 1;
    while (1 << k) - 1 < i {
        k += 1;
    }
    if i == (1 << k) - 1 {
        1 << (k - 1)
    } else {
        i = i - (1 << (k - 1)) + 1;
        luby(i)
    }
}

pub fn solve(p: &Problem, options: &Options) -> Stats {
    let start = Instant::now();
    let mut o = options.clone();
    if o.full_cover_exact {
        o.full_cover = true;
    }
    if o.short_only {
        o.max_solutions = 1;
    }
    if o.max_solutions == 0 {
        return Stats {
            complete: true,
            elapsed: start.elapsed(),
            ..Stats::default()
        };
    }
    let m = Model::new(p, &o);
    let cancel = Arc::new(AtomicBool::new(false));
    let total = Arc::new(AtomicUsize::new(0));
    let deadline = o.time_limit.map(|d| start + d);
    let mut stats = if o.threads <= 1 {
        Search::new(&m, &o, deadline, cancel, total).run(&[])
    } else {
        parallel(&m, &o, deadline, cancel, total)
    };
    stats.solutions = stats.solutions.min(o.max_solutions);
    stats.elapsed = start.elapsed();
    stats
}

fn parallel(
    m: &Model,
    o: &Options,
    deadline: Option<Instant>,
    cancel: Arc<AtomicBool>,
    total: Arc<AtomicUsize>,
) -> Stats {
    // Build disjoint cubes by repeatedly splitting the least constrained cube.
    let mut frontier = vec![vec![]];
    let mut work = Search::new(m, o, deadline, cancel.clone(), total.clone());
    let mut split_stats = Stats::default();
    let mut cubes = vec![];
    while frontier.len() + cubes.len() < 8 * o.threads
        && !frontier.is_empty()
        && !work.interrupted()
    {
        let cube = frontier.remove(0);
        if work.initialize(&cube) {
            if let Some(e) = work.choose() {
                split_stats.decisions += 1;
                for value in [NO, LINE] {
                    let mut next = cube.clone();
                    next.push((e, value));
                    frontier.push(next);
                }
            } else {
                cubes.push((0, cube));
            }
        } else {
            split_stats.conflicts += 1;
        }
        work.undo(0);
    }
    for cube in frontier {
        if work.initialize(&cube) {
            let remaining = work.unknown_edges;
            cubes.push((remaining, cube));
        } else {
            split_stats.conflicts += 1;
        }
        work.undo(0);
    }
    split_stats.propagations = work.stats.propagations;
    split_stats.cubes = cubes.len();
    cubes.sort_by_key(|(n, _)| *n);
    let queue = Mutex::new(cubes);
    let collected = Mutex::new(vec![]);
    std::thread::scope(|scope| {
        for _ in 0..o.threads {
            let queue = &queue;
            let collected = &collected;
            let cancel = cancel.clone();
            let total = total.clone();
            scope.spawn(move || loop {
                if cancel.load(Ordering::Relaxed) || deadline.is_some_and(|d| Instant::now() >= d) {
                    break;
                }
                let job = queue.lock().unwrap().pop();
                let Some((_, cube)) = job else {
                    break;
                };
                let s = Search::new(m, o, deadline, cancel.clone(), total.clone()).run(&cube);
                collected.lock().unwrap().push(s);
            });
        }
    });
    let complete = queue.lock().unwrap().is_empty();
    let mut s = split_stats;
    s.complete = complete;
    for r in collected.into_inner().unwrap() {
        s.decisions += r.decisions;
        s.conflicts += r.conflicts;
        s.propagations += r.propagations;
        s.restarts += r.restarts;
        s.backjumps += r.backjumps;
        s.skipped_levels += r.skipped_levels;
        s.maximum_depth = s.maximum_depth.max(r.maximum_depth);
        s.learnts += r.learnts;
        s.learnt_literals += r.learnt_literals;
        s.reason_count += r.reason_count;
        s.reason_literals += r.reason_literals;
        s.lazy_reasons += r.lazy_reasons;
        s.reason_replays += r.reason_replays;
        s.replay_literals += r.replay_literals;
        s.learnt_db += r.learnt_db;
        s.peak_learnt_db += r.peak_learnt_db;
        s.reductions += r.reductions;
        s.deleted_clauses += r.deleted_clauses;
        s.lbd_histogram
            .resize(s.lbd_histogram.len().max(r.lbd_histogram.len()), 0);
        for (a, b) in s.lbd_histogram.iter_mut().zip(r.lbd_histogram) {
            *a += b;
        }
        s.solutions += r.solutions;
        s.complete &= r.complete;
    }
    s
}

#[cfg(test)]
mod propagation_tests {
    use super::*;

    #[test]
    fn adjacent_shortcut_depends_on_the_noline_edge() {
        let mut p = Problem::new(3, 3, None);
        p[(0, 0)] = Some(1);
        p[(2, 2)] = Some(1);
        let o = Options::default();
        let m = Model::new(&p, &o);
        let mut s = Search::new(
            &m,
            &o,
            None,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
        );
        for (i, e) in [m.he(0, 0), m.he(2, 1), m.ve(1, 1)].into_iter().enumerate() {
            s.level = i + 1;
            s.reason.fill(0);
            s.reason[0] = 1 << s.level;
            assert!(s.assign(e, LINE));
        }
        s.level = 4;
        s.reason.fill(0);
        s.reason[0] = 1 << 4;
        assert!(s.assign(m.ve(0, 1), NO));
        assert!(!s.different(1, 4));
        assert_ne!(
            s.reason[0] & (1 << 4),
            0,
            "adjacent shortcut must depend on its NoLine edge"
        );
    }

    #[test]
    fn dependency_words_and_undo_beyond_256_levels() {
        let p = Problem::new(20, 20, None);
        let o = Options {
            shortcuts: false,
            ..Options::default()
        };
        let m = Model::new(&p, &o);
        let mut s = Search::new(
            &m,
            &o,
            None,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
        );
        s.level = 300;
        s.reason[300 / 64] = 1 << (300 % 64);
        assert!(s.assign(0, LINE));
        let root = s.root(m.edges[0].0);
        s.reason.fill(0);
        s.reason_segment(root);
        assert_eq!(s.reason[4], 1 << 44);
        let mark = s.trail.len();
        let saved = s.root_deps.clone();
        s.reason.fill(0);
        s.reason[1] = 1;
        assert!(s.assign(1, LINE));
        s.reason.fill(0);
        s.reason_segment(s.root(m.edges[0].0));
        assert_eq!(s.reason[1], 1);
        assert_eq!(s.reason[4], 1 << 44);
        s.undo(mark);
        assert_eq!(s.root_deps, saved);
        s.reason.fill(0);
        s.reason_edge(0);
        assert_eq!(s.reason[4], 1 << 44);
        s.undo(0);
        assert!(s.root_deps.iter().all(|&v| v == 0));
    }

    #[test]
    #[ignore = "timing comparison of bitsets and sorted u16 dependency sets"]
    fn dependency_representation_benchmark() {
        use std::hint::black_box;
        let url = "https://puzz.link/p?numlin/15/15/1i1o23k4k5q56k7h8q7h9i6gahabjcg4g3hdejfi-10pfgcl-11k-12g9h-13i-11l2-14g-15-13-15h-16gebj-10odx-17-18-19h-19g8-1ag-1ag-14g-12-17j-18g-1b-16w-1b";
        let p = crate::urls::decode_url(url);
        let o = Options {
            max_solutions: 1,
            restarts: false,
            ..Options::default()
        };
        let m = Model::new(&p, &o);
        let mut s = Search::new(
            &m,
            &o,
            None,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
        );
        assert!(s.initialize(&[]));
        s.dfs();
        let mut sets = vec![];
        for e in 0..m.edges.len() {
            let start = e * s.dep_words;
            sets.push(s.edge_deps[start..start + s.edge_dep_len[e]].to_vec());
        }
        let sparse: Vec<Vec<u16>> = sets
            .iter()
            .map(|set| {
                set.iter()
                    .enumerate()
                    .flat_map(|(k, &bits)| {
                        (0..64)
                            .filter(move |&bit| bits & (1 << bit) != 0)
                            .map(move |bit| (k * 64 + bit) as u16)
                    })
                    .collect()
            })
            .collect();
        let count = 2000 * sets.len();
        let mut bits_out = vec![0; s.dep_words];
        let started = Instant::now();
        for _ in 0..2000 {
            for i in 0..sets.len() {
                let a = black_box(&sets[i]);
                let b = black_box(&sets[(i * 13 + 7) % sets.len()]);
                bits_out.fill(0);
                for k in 0..a.len().max(b.len()) {
                    bits_out[k] = a.get(k).copied().unwrap_or(0) | b.get(k).copied().unwrap_or(0);
                }
                black_box(&bits_out);
            }
        }
        let bitset_ns = started.elapsed().as_nanos() as f64 / count as f64;
        let mut vec_out = Vec::with_capacity(m.edges.len());
        let started = Instant::now();
        for _ in 0..2000 {
            for i in 0..sets.len() {
                let a = black_box(&sparse[i]);
                let b = black_box(&sparse[(i * 13 + 7) % sets.len()]);
                vec_out.clear();
                let (mut x, mut y) = (0, 0);
                while x < a.len() || y < b.len() {
                    if y == b.len() || (x < a.len() && a[x] < b[y]) {
                        vec_out.push(a[x]);
                        x += 1;
                    } else if x == a.len() || b[y] < a[x] {
                        vec_out.push(b[y]);
                        y += 1;
                    } else {
                        vec_out.push(a[x]);
                        x += 1;
                        y += 1;
                    }
                }
                black_box(&vec_out);
            }
        }
        let sorted_vec_ns = started.elapsed().as_nanos() as f64 / count as f64;
        let report = format!("{{\"pairs\":{count},\"bitset_ns_per_union\":{bitset_ns},\"sorted_u16_ns_per_union\":{sorted_vec_ns},\"sample\":\"last edge dependencies from ex1 max1 DFS\",\"allocation\":\"both scratch buffers preallocated\"}}\n");
        std::fs::write("benchmarks/dependency-representation.json", report).unwrap();
        eprintln!("dependency union: bitset {bitset_ns:.2} ns, sorted u16 {sorted_vec_ns:.2} ns");
    }

    #[test]
    fn partial_deductions_are_bruteforce_impossible() {
        fn find(parent: &[usize; 9], mut v: usize) -> usize {
            while parent[v] != v {
                v = parent[v];
            }
            v
        }
        let mut seed = 123456789u64;
        for (full, shortcuts) in [(false, false), (false, true), (true, false)] {
            for entries in [vec![(0, 1), (8, 1)], vec![(0, 1), (8, 1), (2, 2), (6, 2)]] {
                let mut p = Problem::new(3, 3, None);
                for (v, label) in entries {
                    p[(v / 3, v % 3)] = Some(label);
                }
                let o = Options {
                    full_cover: full,
                    shortcuts,
                    restarts: false,
                    ..Options::default()
                };
                let m = Model::new(&p, &o);
                let ne = m.edges.len();
                let mut solutions = vec![];
                for bits in 0..1usize << ne {
                    let mut degree = [0u8; 9];
                    let mut parent = [0, 1, 2, 3, 4, 5, 6, 7, 8];
                    let mut valid = true;
                    for (e, &(a, b)) in m.edges.iter().enumerate() {
                        if bits >> e & 1 == 0 {
                            continue;
                        }
                        degree[a] += 1;
                        degree[b] += 1;
                        let ra = find(&parent, a);
                        let rb = find(&parent, b);
                        if ra == rb {
                            valid = false;
                            break;
                        }
                        parent[rb] = ra;
                    }
                    if !valid {
                        continue;
                    }
                    for v in 0..9 {
                        let d = degree[v];
                        if !(if m.clue[v] != 0 {
                            d == 1
                        } else if full {
                            d == 2
                        } else {
                            d == 0 || d == 2
                        }) {
                            valid = false;
                            break;
                        }
                        if m.clue[v] != 0 {
                            for u in 0..v {
                                if m.clue[u] != 0
                                    && m.clue[u] != m.clue[v]
                                    && find(&parent, u) == find(&parent, v)
                                {
                                    valid = false;
                                }
                            }
                        }
                    }
                    if !valid {
                        continue;
                    }
                    if m.clauses.iter().all(|c| {
                        c.iter()
                            .any(|&l| (bits >> (l.unsigned_abs() as usize - 1) & 1 != 0) == (l > 0))
                    }) {
                        let mut shortcut_valid = true;
                        if shortcuts && !full {
                            let labels: Vec<_> = (0..9)
                                .map(|v| {
                                    if degree[v] == 0 {
                                        return 0;
                                    }
                                    (0..9)
                                        .find(|&u| {
                                            m.clue[u] != 0 && find(&parent, u) == find(&parent, v)
                                        })
                                        .map(|u| m.clue[u])
                                        .unwrap_or(0)
                                })
                                .collect();
                            for stride in [1, 3] {
                                for row in 0..3 {
                                    let start = if stride == 1 { row * 3 } else { row };
                                    let mut previous = None;
                                    for i in 0..3 {
                                        let a = start + i * stride;
                                        if degree[a] == 0 {
                                            continue;
                                        }
                                        if let Some(b) = previous {
                                            if labels[a] == labels[b]
                                                && (a - b > stride
                                                    || bits >> m.between(a, b) & 1 == 0)
                                            {
                                                shortcut_valid = false;
                                            }
                                        }
                                        previous = Some(a);
                                    }
                                }
                            }
                        }
                        if shortcut_valid {
                            solutions.push(bits);
                        }
                    }
                }
                for case in 0..200 {
                    let mut fixed = vec![];
                    for e in 0..ne {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        if seed % 3 == 0 {
                            let line = if case % 2 == 0 && !solutions.is_empty() {
                                solutions[case % solutions.len()] >> e & 1 != 0
                            } else {
                                seed & 4 != 0
                            };
                            fixed.push((e, if line { LINE } else { NO }));
                        }
                    }
                    let support: Vec<_> = solutions
                        .iter()
                        .copied()
                        .filter(|bits| {
                            fixed
                                .iter()
                                .all(|&(e, s)| (bits >> e & 1 != 0) == (s == LINE))
                        })
                        .collect();
                    let mut search = Search::new(
                        &m,
                        &o,
                        None,
                        Arc::new(AtomicBool::new(false)),
                        Arc::new(AtomicUsize::new(0)),
                    );
                    if !search.initialize(&fixed) {
                        assert!(support.is_empty(), "unsound partial conflict");
                        continue;
                    }
                    for e in 0..ne {
                        if search.edge[e] != UNKNOWN {
                            assert!(
                                support
                                    .iter()
                                    .all(|bits| (bits >> e & 1 != 0) == (search.edge[e] == LINE)),
                                "excluded feasible edge value full={full}, case={case}, edge={e}"
                            );
                        }
                    }

                    let mut explained = Search::new(
                        &m,
                        &o,
                        None,
                        Arc::new(AtomicBool::new(false)),
                        Arc::new(AtomicUsize::new(0)),
                    );
                    if !explained.initialize(&[]) {
                        continue;
                    }
                    let mut decisions = vec![(NONE, UNKNOWN)];
                    for &(edge, value) in &fixed {
                        if explained.edge[edge] != UNKNOWN {
                            continue;
                        }
                        explained.level += 1;
                        decisions.push((edge, value));
                        explained.decision_edges.push(edge);
                        explained.reason.fill(0);
                        let l = explained.level;
                        explained.reason[l / 64] = 1 << (l % 64);
                        let ok = explained.assign(edge, value) && explained.propagate();
                        let agrees = |bits: usize, deps: &[u64]| {
                            decisions.iter().enumerate().skip(1).all(|(l, &(e, v))| {
                                deps[l / 64] & (1 << (l % 64)) == 0
                                    || (bits >> e & 1 != 0) == (v == LINE)
                            })
                        };
                        if !ok {
                            assert!(
                                solutions
                                    .iter()
                                    .all(|&bits| !agrees(bits, &explained.reason)),
                                "conflict must be impossible under its dependencies alone"
                            );
                            break;
                        }
                        for e in 0..ne {
                            if explained.edge[e] == UNKNOWN {
                                continue;
                            }
                            let start = e * explained.dep_words;
                            let deps =
                                &explained.edge_deps[start..start + explained.edge_dep_len[e]];
                            assert!(
                                solutions
                                    .iter()
                                    .filter(|&&bits| agrees(bits, deps))
                                    .all(
                                        |&bits| (bits >> e & 1 != 0) == (explained.edge[e] == LINE)
                                    ),
                                "edge implication must follow from its dependencies alone"
                            );
                        }
                    }
                }
            }
        }
    }

    // Independent Boolean unit-propagation oracle. Local degree relations are
    // converted to all their implicates; labels use a one-hot equality encoding.
    // This checks partial states, rather than only counts at completed solutions.
    #[test]
    fn random_partial_assignments_match_clause_units() {
        let mut random = 0x1234_5678_90ab_cdefu64;
        let mut next = || {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random as usize
        };
        for full in [false, true] {
            for case in 0..500 {
                let mut p = Problem::new(3, 3, None);
                let mut cells: Vec<_> = (0..9).collect();
                for i in 0..4 {
                    let j = i + next() % (9 - i);
                    cells.swap(i, j);
                    p[(cells[i] / 3, cells[i] % 3)] = Some((i / 2) as i32);
                }
                let o = Options {
                    full_cover: full,
                    restarts: false,
                    ..Options::default()
                };
                let m = Model::new(&p, &o);
                let ne = m.edges.len();
                let atom = |v: usize, label: usize| (ne + 2 * v + label + 1) as i32;
                let mut clauses = m.clauses.clone();
                for v in 0..9 {
                    let adj: Vec<_> = m.adjacent[v].iter().copied().filter(|&e| e < ne).collect();
                    let valid = |bits: usize| {
                        let d = bits.count_ones();
                        if m.clue[v] != 0 {
                            d == 1
                        } else if full {
                            d == 2
                        } else {
                            d == 0 || d == 2
                        }
                    };
                    for pattern in 0..3usize.pow(adj.len() as u32) {
                        let mut n = pattern;
                        let mut partial = vec![];
                        for &e in &adj {
                            partial.push((e, n % 3));
                            n /= 3;
                        }
                        let supported = (0..1usize << adj.len()).any(|bits| {
                            valid(bits)
                                && partial.iter().enumerate().all(|(i, &(_, s))| {
                                    s == 0 || ((bits >> i & 1 != 0) == (s == 1))
                                })
                        });
                        if !supported {
                            clauses.push(
                                partial
                                    .iter()
                                    .filter(|(_, s)| *s != 0)
                                    .map(|&(e, s)| {
                                        if s == 1 {
                                            -(e as i32 + 1)
                                        } else {
                                            e as i32 + 1
                                        }
                                    })
                                    .collect(),
                            );
                        }
                    }
                    clauses.push(vec![atom(v, 0), atom(v, 1)]);
                    clauses.push(vec![-atom(v, 0), -atom(v, 1)]);
                    if m.clue[v] != 0 {
                        clauses.push(vec![atom(v, m.clue[v] - 1)]);
                    }
                }
                for (e, &(a, b)) in m.edges.iter().enumerate() {
                    for label in 0..2 {
                        clauses.push(vec![-(e as i32 + 1), -atom(a, label), atom(b, label)]);
                        clauses.push(vec![-(e as i32 + 1), atom(a, label), -atom(b, label)]);
                    }
                }
                let mut fixed = vec![];
                let mut values = vec![0u8; ne + 18];
                for (e, value) in values.iter_mut().take(ne).enumerate() {
                    if next() % 3 == 0 {
                        *value = 1 + (next() % 2) as u8;
                        fixed.push((e, *value));
                    }
                }
                let mut contradiction = false;
                loop {
                    let mut changed = false;
                    for c in &clauses {
                        let mut unset = vec![];
                        let mut satisfied = false;
                        for &lit in c {
                            let e = lit.unsigned_abs() as usize - 1;
                            if values[e] == 0 {
                                unset.push(lit);
                            } else if (values[e] == LINE) == (lit > 0) {
                                satisfied = true;
                                break;
                            }
                        }
                        if satisfied {
                            continue;
                        }
                        if unset.is_empty() {
                            contradiction = true;
                            break;
                        }
                        if unset.len() == 1 {
                            let lit = unset[0];
                            values[lit.unsigned_abs() as usize - 1] =
                                if lit > 0 { LINE } else { NO };
                            changed = true;
                        }
                    }
                    if contradiction || !changed {
                        break;
                    }
                }
                let mut s = Search::new(
                    &m,
                    &o,
                    None,
                    Arc::new(AtomicBool::new(false)),
                    Arc::new(AtomicUsize::new(0)),
                );
                if s.initialize(&fixed) {
                    assert!(
                        !contradiction,
                        "missed clause conflict full={full}, case={case}"
                    );
                    for e in 0..ne {
                        if values[e] != UNKNOWN {
                            assert_eq!(s.edge[e],values[e],"missed degree/geometric/equality unit full={full}, case={case}, edge={e}");
                        }
                    }
                    for v in 0..9 {
                        for label in 0..2 {
                            if values[ne + 2 * v + label] == NO && s.active(v) {
                                assert_eq!(
                                    s.domains[s.root(v) * s.words] & (1 << label),
                                    0,
                                    "missed equality-domain unit"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
