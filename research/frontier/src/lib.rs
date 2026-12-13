//! Numberlink solution counting by an edge-frontier mate-array DP.
//!
//! A clue has a virtual edge to a terminal, so its augmented degree must end
//! at two (one real edge). Non-clues must end at zero or two. Only partial
//! path endpoints carry mates; completed paths need no further state.

use numlin_native::Problem;
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::time::{Duration, Instant};

pub type Edge = (usize, usize);

#[derive(Clone, Debug)]
pub struct Options {
    /// Sound bracket pruning: positional pairs are checked separately;
    /// terminal pairs are checked only when no positional pair remains.
    pub bracket: bool,
    /// Forbid three or more selected boundary edges around any unit cell.
    pub no_detour: bool,
    /// Experimental: require every cell to be used (no degree-0 non-clue cells).
    pub full_cover: bool,
    pub answer: bool,
    pub max_states: usize,
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            bracket: true,
            no_detour: false,
            full_cover: false,
            answer: true,
            max_states: 200_000_000,
            verbose: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub max_layer_states: usize,
    /// Includes the initial layer, and the partial last layer on an abort.
    pub total_states: u128,
    pub elapsed: Duration,
}

#[derive(Debug)]
pub struct SolveResult {
    pub count: u64,
    /// Choices in `grid_edges` order; absent when disabled or unsatisfiable.
    pub answer: Option<Vec<bool>>,
    pub stats: Stats,
}

#[derive(Debug)]
pub enum SolveError {
    InvalidProblem(String),
    MaxStates {
        layer: usize,
        states: usize,
        stats: Stats,
    },
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProblem(message) => write!(f, "{message}"),
            Self::MaxStates { layer, states, .. } => {
                write!(f, "ABORT: layer {layer} has {states} states")
            }
        }
    }
}

impl std::error::Error for SolveError {}

/// Row-major vertices, right edge before down edge. Vertex IDs are y * w + x.
pub fn grid_edges(height: usize, width: usize) -> Vec<Edge> {
    let mut edges = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let v = y * width + x;
            if x + 1 < width {
                edges.push((v, v + 1));
            }
            if y + 1 < height {
                edges.push((v, v + width));
            }
        }
    }
    edges
}

// Four bytes per slot: two degree bits, three edge-history bits, and a
// 27-bit mate code. Edge history stays zero unless no_detour is enabled.
// Mate zero means none, i+1 means Pos(i), and TERMINAL | c means
// Terminal(c). Labels are densely remapped, preserving their equality.
const UP_LINE: u32 = 1 << 2;
const CELL_TOP: u32 = 1 << 3;
const RIGHT_LINE: u32 = 1 << 4;
const HISTORY: u32 = UP_LINE | CELL_TOP | RIGHT_LINE;
const TERMINAL: u32 = 1 << 26;
const NONE: usize = usize::MAX;
type State = Vec<u32>;
type Layer = HashMap<State, u64, BuildHasherDefault<FrontierHasher>>;

/// Deterministic Fx-style mixing for the packed words in a frontier key.
#[derive(Default)]
struct FrontierHasher(u64);

impl FrontierHasher {
    fn mix(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for FrontierHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(4);
        for chunk in &mut chunks {
            self.write_u32(u32::from_le_bytes(chunk.try_into().unwrap()));
        }
        for &byte in chunks.remainder() {
            self.mix(u64::from(byte));
        }
    }

    fn write_u32(&mut self, word: u32) {
        self.mix(u64::from(word));
    }

    fn write_usize(&mut self, word: usize) {
        self.mix(word as u64);
    }
}

fn slot(degree: u32, mate: u32) -> u32 {
    (mate << 5) | degree
}

fn mate(value: u32) -> u32 {
    value >> 5
}

struct Step {
    // These are the actual frontiers: processed AND unprocessed incidence.
    before: Vec<usize>,
    after: Vec<usize>,
    // A step temporarily includes both edge endpoints, even if one enters
    // and leaves immediately (for example a corner on a one-row board).
    initial: State,
    before_to_work: Vec<usize>,
    work_to_after: Vec<usize>,
    leaving: Vec<usize>,
    u: usize,
    v: usize,
    right: bool,
    cell_above: bool,
    has_right: bool,
    has_left: bool,
    has_down: bool,
}

fn prepare(problem: &Problem) -> Result<(Vec<Step>, usize), SolveError> {
    let h = problem.height();
    let w = problem.width();
    if h == 0 || w == 0 {
        return Err(SolveError::InvalidProblem("empty grid dimensions".into()));
    }
    let cells = h
        .checked_mul(w)
        .ok_or_else(|| SolveError::InvalidProblem("grid dimensions overflow".into()))?;
    if cells >= TERMINAL as usize {
        return Err(SolveError::InvalidProblem(
            "grid exceeds packed state capacity".into(),
        ));
    }
    let mut labels = HashMap::new();
    let mut clues = vec![None; cells];
    for (v, clue) in clues.iter_mut().enumerate() {
        if let Some(c) = problem[(v / w, v % w)] {
            if c < 1 {
                return Err(SolveError::InvalidProblem(
                    "clue labels must be positive".into(),
                ));
            }
            let next = labels.len();
            let (id, occurrences) = labels.entry(c).or_insert((next, 0));
            *occurrences += 1;
            *clue = Some(*id as u32);
        }
    }
    if labels.values().any(|&(_, occurrences)| occurrences != 2) {
        return Err(SolveError::InvalidProblem(
            "each clue label must occur exactly twice".into(),
        ));
    }

    let edges = grid_edges(h, w);
    let mut last = vec![NONE; cells];
    for (i, &(u, v)) in edges.iter().enumerate() {
        last[u] = i;
        last[v] = i;
    }
    let mut frontier = Vec::new();
    let mut steps = Vec::with_capacity(edges.len());
    for (i, (u, v)) in edges.into_iter().enumerate() {
        let before = frontier.clone();
        let mut work = before.clone();
        for endpoint in [u, v] {
            if !work.contains(&endpoint) {
                work.push(endpoint);
            }
        }
        // Before/after have at most one vertex per column. The row tie-break
        // is only needed in the temporary frontier for a down edge.
        work.sort_unstable_by_key(|&vertex| (vertex % w, vertex / w));
        let before_to_work = before
            .iter()
            .map(|a| work.iter().position(|b| a == b).unwrap())
            .collect();
        frontier = work
            .iter()
            .copied()
            .filter(|&vertex| last[vertex] > i)
            .collect();
        let work_to_after: Vec<_> = work
            .iter()
            .map(|a| frontier.iter().position(|b| a == b).unwrap_or(NONE))
            .collect();
        let leaving = work_to_after
            .iter()
            .enumerate()
            .filter_map(|(i, &a)| (a == NONE).then_some(i))
            .collect();
        let initial = work
            .iter()
            .map(|&vertex| match clues[vertex] {
                Some(c) => slot(1, TERMINAL | c),
                None => 0,
            })
            .collect();
        steps.push(Step {
            before,
            after: frontier.clone(),
            initial,
            before_to_work,
            work_to_after,
            leaving,
            u: work.iter().position(|&a| a == u).unwrap(),
            v: work.iter().position(|&a| a == v).unwrap(),
            right: u / w == v / w,
            cell_above: u / w > 0,
            has_right: u % w + 1 < w,
            has_left: u % w > 0,
            has_down: u / w + 1 < h,
        });
    }
    Ok((steps, labels.len()))
}

struct Scratch {
    work: State,
    out: State,
    partners: Vec<usize>,
    stack: Vec<usize>,
    first_terminal: Vec<usize>,
    touched: Vec<usize>,
}

impl Scratch {
    fn new(labels: usize) -> Self {
        Self {
            work: Vec::new(),
            out: Vec::new(),
            partners: Vec::new(),
            stack: Vec::new(),
            first_terminal: vec![NONE; labels],
            touched: Vec::new(),
        }
    }

    fn noncrossing(&mut self) -> bool {
        // Pos-Pos pairs are paths in the PROCESSED region, whereas a pair
        // of equal terminals requires a connection in the REMAINING region.
        // Mixing these chords in one stack is unsound: a future connection
        // may use an existing Pos-Pos path as a bridge. Even terminal chords
        // can cross if a bridge provides a route on the processed side.
        // Without bridges, equal terminal endpoints must be joined wholly
        // in the remaining disk, so the usual bracket test is necessary.
        let has_positional_pair = self.out.iter().any(|&value| {
            let m = mate(value);
            m != 0 && m & TERMINAL == 0
        });
        self.partners.clear();
        self.partners.resize(self.out.len(), NONE);
        self.touched.clear();
        for (i, &value) in self.out.iter().enumerate() {
            let m = mate(value);
            if m & TERMINAL != 0 {
                if has_positional_pair {
                    continue;
                }
                let c = (m & !TERMINAL) as usize;
                let first = self.first_terminal[c];
                if first == NONE {
                    self.first_terminal[c] = i;
                    self.touched.push(c);
                } else {
                    self.partners[i] = first;
                    self.partners[first] = i;
                }
            } else if m != 0 {
                self.partners[i] = m as usize - 1;
            }
        }
        for &c in &self.touched {
            self.first_terminal[c] = NONE;
        }
        self.stack.clear();
        for (i, &other) in self.partners.iter().enumerate() {
            if other == NONE {
                continue;
            }
            if other > i {
                self.stack.push(other);
            } else if self.stack.pop() != Some(i) {
                return false;
            }
        }
        self.stack.is_empty()
    }

    /// On success `out` is the canonical state in the AFTER frontier.
    fn transition(&mut self, step: &Step, state: &[u32], line: bool, options: &Options) -> bool {
        debug_assert_eq!(state.len(), step.before.len());
        self.work.clone_from(&step.initial);
        for (i, &to) in step.before_to_work.iter().enumerate() {
            let value = state[i];
            let m = mate(value);
            let mapped = if m != 0 && m & TERMINAL == 0 {
                step.before_to_work[m as usize - 1] as u32 + 1
            } else {
                m
            };
            self.work[to] = slot(value & 3, mapped) | (value & HISTORY);
        }
        if options.no_detour && step.right && step.cell_above {
            let left = self.work[step.u];
            let right = self.work[step.v];
            let selected = u32::from(left & CELL_TOP != 0)
                + u32::from(left & UP_LINE != 0)
                + u32::from(right & UP_LINE != 0)
                + u32::from(line);
            // Even an absent bottom edge is invalid if the other three
            // edges already form a detour.
            if selected >= 3 {
                return false;
            }
        }
        if line {
            let u = step.u;
            let v = step.v;
            let du = self.work[u] & 3;
            let dv = self.work[v] & 3;
            if du >= 2 || dv >= 2 {
                return false;
            }
            let a = if du == 0 {
                u as u32 + 1
            } else {
                mate(self.work[u])
            };
            let b = if dv == 0 {
                v as u32 + 1
            } else {
                mate(self.work[v])
            };
            // The two endpoints already belong to the same partial path.
            if a == v as u32 + 1 || b == u as u32 + 1 {
                return false;
            }
            debug_assert!(a != 0 && b != 0);
            self.work[u] = (self.work[u] & HISTORY) | (du + 1);
            self.work[v] = (self.work[v] & HISTORY) | (dv + 1);
            match (a & TERMINAL != 0, b & TERMINAL != 0) {
                (true, true) => {
                    if a != b {
                        return false;
                    }
                }
                (false, true) => {
                    self.work[a as usize - 1] = (self.work[a as usize - 1] & HISTORY) | slot(1, b);
                }
                (true, false) => {
                    self.work[b as usize - 1] = (self.work[b as usize - 1] & HISTORY) | slot(1, a);
                }
                (false, false) => {
                    self.work[a as usize - 1] = (self.work[a as usize - 1] & HISTORY) | slot(1, b);
                    self.work[b as usize - 1] = (self.work[b as usize - 1] & HISTORY) | slot(1, a);
                }
            }
        }
        if options.no_detour {
            if step.right {
                self.work[step.u] &= !HISTORY;
                if step.has_down && line {
                    self.work[step.u] |= RIGHT_LINE;
                }
            } else {
                // The down edge introduces the next row's vertex. Its up
                // edge also bounds the cell to its left at the last column.
                if step.has_right && self.work[step.u] & RIGHT_LINE != 0 {
                    self.work[step.v] |= CELL_TOP;
                }
                if (step.has_right || step.has_left) && line {
                    self.work[step.v] |= UP_LINE;
                }
                self.work[step.u] &= !HISTORY;
            }
        }
        if step.leaving.iter().any(|&i| self.work[i] & 3 == 1) {
            return false;
        }
        if options.full_cover && step.leaving.iter().any(|&i| self.work[i] & 3 == 0) {
            return false;
        }
        self.out.clear();
        for (i, &to) in step.work_to_after.iter().enumerate() {
            if to == NONE {
                continue;
            }
            let value = self.work[i];
            let m = mate(value);
            let mapped = if m != 0 && m & TERMINAL == 0 {
                let other = step.work_to_after[m as usize - 1];
                debug_assert_ne!(other, NONE, "a path endpoint cannot leave");
                other as u32 + 1
            } else {
                m
            };
            self.out.push(slot(value & 3, mapped) | (value & HISTORY));
        }
        debug_assert_eq!(self.out.len(), step.after.len());
        !options.bracket || self.noncrossing()
    }
}

fn add_count(layer: &mut Layer, state: &[u32], count: u64) {
    if let Some(existing) = layer.get_mut(state) {
        *existing = existing.saturating_add(count);
    } else {
        layer.insert(state.to_vec(), count);
    }
}

fn record_layer(stats: &mut Stats, states: usize) {
    stats.max_layer_states = stats.max_layer_states.max(states);
    stats.total_states += states as u128;
}

/// Count raw solutions, optionally forbidding trivial detours.
/// Layers are numbered 0 (initial) through the number of grid edges.
pub fn solve(problem: &Problem, options: &Options) -> Result<SolveResult, SolveError> {
    let start = Instant::now();
    let (steps, labels) = prepare(problem)?;
    let mut scratch = Scratch::new(labels);
    let mut stats = Stats::default();
    let mut current = Layer::default();
    current.insert(Vec::new(), 1);
    let mut layers = Vec::new();
    record_layer(&mut stats, 1);
    if options.max_states == 0 {
        stats.elapsed = start.elapsed();
        if options.verbose {
            eprintln!("max layer states: {}", stats.max_layer_states);
        }
        return Err(SolveError::MaxStates {
            layer: 0,
            states: 1,
            stats,
        });
    }
    for (i, step) in steps.iter().enumerate() {
        let mut next = Layer::default();
        for (state, &count) in &current {
            for line in [false, true] {
                if scratch.transition(step, state, line, options) {
                    add_count(&mut next, &scratch.out, count);
                    // Stop at the first excess, without allocating an entire
                    // over-limit layer. Statistics include this partial layer.
                    if next.len() > options.max_states {
                        record_layer(&mut stats, next.len());
                        stats.elapsed = start.elapsed();
                        if options.verbose {
                            eprintln!("max layer states: {}", stats.max_layer_states);
                        }
                        return Err(SolveError::MaxStates {
                            layer: i + 1,
                            states: next.len(),
                            stats,
                        });
                    }
                }
            }
        }
        record_layer(&mut stats, next.len());
        if options.verbose && (i + 1) % 25 == 0 {
            eprintln!("layer {}: {} states", i + 1, next.len());
        }
        if options.answer {
            layers.push(current);
        }
        current = next;
    }
    let count = current.get(&[][..]).copied().unwrap_or(0);
    let answer = if options.answer && count > 0 {
        // Each saved layer is the one BEFORE its corresponding edge. Counts
        // need not be inverted: any positive predecessor reconstructs a path.
        layers.push(current);
        let mut target = Vec::new();
        let mut chosen = vec![false; steps.len()];
        for i in (0..steps.len()).rev() {
            let mut predecessor = None;
            'search: for (state, &ways) in &layers[i] {
                if ways == 0 {
                    continue;
                }
                for line in [false, true] {
                    if scratch.transition(&steps[i], state, line, options) && scratch.out == target
                    {
                        predecessor = Some(state.clone());
                        chosen[i] = line;
                        break 'search;
                    }
                }
            }
            target = predecessor.expect("positive state must have a predecessor");
        }
        Some(chosen)
    } else {
        None
    };
    stats.elapsed = start.elapsed();
    if options.verbose {
        eprintln!("max layer states: {}", stats.max_layer_states);
    }
    Ok(SolveResult {
        count,
        answer,
        stats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precomputed_frontiers_match_incidence_definition() {
        for h in 1..=5 {
            for w in 1..=5 {
                let p = Problem::new(h, w, None);
                let edges = grid_edges(h, w);
                let (steps, _) = prepare(&p).unwrap();
                let mut total = vec![0; h * w];
                let mut processed = vec![0; h * w];
                for &(u, v) in &edges {
                    total[u] += 1;
                    total[v] += 1;
                }
                let expected = |processed: &[usize]| {
                    let mut vertices: Vec<_> = (0..h * w)
                        .filter(|&v| processed[v] > 0 && processed[v] < total[v])
                        .collect();
                    vertices.sort_unstable_by_key(|&v| v % w);
                    vertices
                };
                for (step, &(u, v)) in steps.iter().zip(&edges) {
                    assert_eq!(step.before, expected(&processed));
                    processed[u] += 1;
                    processed[v] += 1;
                    assert_eq!(step.after, expected(&processed));
                    assert!(step.after.windows(2).all(|pair| pair[0] % w < pair[1] % w));
                }
            }
        }
    }

    #[test]
    fn count_saturates() {
        let mut layer = Layer::default();
        add_count(&mut layer, &[], u64::MAX - 1);
        add_count(&mut layer, &[], 3);
        assert_eq!(layer[&Vec::new()], u64::MAX);
    }

    #[test]
    fn frontier_history_only_keeps_unconsumed_edges() {
        for h in 1..=4 {
            for w in 1..=4 {
                let mut p = Problem::new(h, w, None);
                if h * w > 1 {
                    p[(0, 0)] = Some(1);
                    p[(h - 1, w - 1)] = Some(1);
                }
                let (steps, labels) = prepare(&p).unwrap();
                for no_detour in [false, true] {
                    let options = Options {
                        no_detour,
                        ..Options::default()
                    };
                    let mut scratch = Scratch::new(labels);
                    let mut current = Layer::default();
                    current.insert(Vec::new(), 1);
                    let mut right_done = vec![false; h * w];
                    let mut down_done = vec![false; h * w];
                    for (step, (u, _)) in steps.iter().zip(grid_edges(h, w)) {
                        if step.right {
                            right_done[u] = true;
                        } else {
                            down_done[u] = true;
                        }
                        let mut next = Layer::default();
                        for (state, &count) in &current {
                            for line in [false, true] {
                                if !scratch.transition(step, state, line, &options) {
                                    continue;
                                }
                                for (&value, &v) in scratch.out.iter().zip(&step.after) {
                                    let mut allowed = 0;
                                    if no_detour {
                                        if v / w > 0 && !right_done[v] && w > 1 {
                                            allowed |= UP_LINE;
                                            if v % w + 1 < w {
                                                allowed |= CELL_TOP;
                                            }
                                        }
                                        if right_done[v] && !down_done[v] && v / w + 1 < h {
                                            allowed |= RIGHT_LINE;
                                        }
                                    }
                                    assert_eq!(value & HISTORY & !allowed, 0);
                                }
                                add_count(&mut next, &scratch.out, count);
                            }
                        }
                        current = next;
                    }
                }
            }
        }
    }

    #[test]
    fn bracket_stack_checks_both_kinds_of_pairs() {
        let mut scratch = Scratch::new(2);
        scratch.out = vec![slot(1, 3), slot(1, TERMINAL), slot(1, 1), slot(1, TERMINAL)];
        // A terminal demand may cross a processed path: that path can be
        // used as a bridge. This is the regression exposed by brute force.
        assert!(scratch.noncrossing());
        scratch.out = vec![slot(1, 3), slot(1, 4), slot(1, 1), slot(1, 2)];
        assert!(!scratch.noncrossing());
        scratch.out = vec![
            slot(1, TERMINAL),
            slot(1, TERMINAL | 1),
            slot(1, TERMINAL),
            slot(1, TERMINAL | 1),
        ];
        assert!(!scratch.noncrossing());
        scratch.out = vec![slot(1, 4), slot(1, TERMINAL), slot(1, TERMINAL), slot(1, 1)];
        assert!(scratch.noncrossing());
        // Unpaired terminals do not introduce an artificial boundary chord.
        scratch.out = vec![slot(1, TERMINAL), slot(1, TERMINAL | 1)];
        assert!(scratch.noncrossing());
    }
}
