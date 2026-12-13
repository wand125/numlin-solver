//! Native explanations use true antecedent literals; clauses use disjunctions.
//! The resolution/minimization and watch conventions follow Glucose Solver.cc.
use super::*;
use std::collections::VecDeque;

#[derive(Clone)]
pub(super) enum AssignmentReason {
    Decision,
    Native(std::ops::Range<usize>),
    Clause(usize),
    LabelExclusion {
        segment: usize,
        before: usize,
        proof: Rc<Vec<i32>>,
        atom: Option<usize>,
    },
}
pub(super) struct Clause {
    lits: Vec<i32>,
    lbd: usize,
    activity: f64,
    learnt: bool,
    blocker: bool,
    deleted: bool,
}
fn var(l: i32) -> usize {
    l.unsigned_abs() as usize - 1
}
fn watch(l: i32) -> usize {
    2 * var(l) + usize::from(l < 0)
}

// Glucose search(): curRestart = conflicts / nbclausesbeforereduce + 1,
// then nbclausesbeforereduce += incReduceDB; the threshold is their product.
fn next_reduction(conflicts: u64, interval: &mut u64) -> u64 {
    let epoch = conflicts / *interval + 1;
    *interval += 300;
    epoch * *interval
}

impl Search<'_> {
    pub(super) fn record_reason(&mut self, e: usize) {
        let start = self.reason_store.len();
        self.reason_marks.push(start);
        self.assignment_pos[e] = self.assigned.len();
        if let Some(reason) = self.pending_native.take() {
            self.reasons[e] = reason;
            self.stats.lazy_reasons += 1;
        } else if let Some(c) = self.pending_clause {
            self.reasons[e] = AssignmentReason::Clause(c);
        } else {
            for k in 0..self.reason.len() {
                let mut bits = self.reason[k];
                while bits != 0 {
                    let v = k * 64 + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    debug_assert!(v != e && self.edge[v] != UNKNOWN);
                    self.reason_store.push(self.true_lit(v));
                }
            }
            for &v in &self.aux_reason {
                debug_assert!(v != e && self.edge[v] != UNKNOWN);
                self.reason_store.push(self.true_lit(v));
            }
            let end = self.reason_store.len();
            self.stats.reason_count += 1;
            self.stats.reason_literals += (end - start) as u64;
            self.reasons[e] = AssignmentReason::Native(start..end);
        }
        self.levels[e] = self.level;
    }
    pub(super) fn label_atom(&self, cell: usize, label: usize) -> usize {
        self.m.edges.len() + 1 + cell * self.m.labels + label
    }
    pub(super) fn assign_atom(&mut self, e: usize, value: u8) -> bool {
        if self.edge[e] != UNKNOWN {
            if self.edge[e] == value {
                return true;
            }
            self.reason_edge(e);
            return false;
        }
        self.record_reason(e);
        self.edge[e] = value;
        self.trail.push(Undo::Atom(e));
        self.assigned.push(e);
        self.stats.propagations += 1;
        let atom = e - self.m.edges.len() - 1;
        let cell = atom / self.m.labels;
        let label = atom % self.m.labels;
        let index = cell * self.words + label / 64;
        if value == LINE {
            self.label_yes[index] |= 1 << (label % 64);
        } else {
            self.label_no[index] |= 1 << (label % 64);
        }
        if value == LINE && !self.must_use[cell] {
            self.trail.push(Undo::Used(cell));
            self.must_use[cell] = true;
            self.used_reason[cell] = e;
            if self.m.clue[cell] == 0 && self.degree[cell] == 0 {
                self.short_candidates -= 1;
            }
        }
        self.enqueue(cell);
        true
    }
    pub(super) fn propagate_labels(&mut self, v: usize) -> bool {
        if self.m.labels == 0 {
            return true;
        }
        let r = self.root(v);
        // Visit only atom facts that can still shrink this domain. Keep the
        // original ascending-label order, including positive-atom feedback.
        for word in 0..self.words {
            let base = v * self.words + word;
            let mut facts =
                (self.label_no[base] & self.domains[r * self.words + word]) | self.label_yes[base];
            while facts != 0 {
                let k = word * 64 + facts.trailing_zeros() as usize;
                facts &= facts - 1;
                let e = self.label_atom(v, k);
                for target_word in 0..self.words {
                    let mut removed = self.domains[r * self.words + target_word];
                    if self.edge[e] == NO {
                        removed &= if word == target_word {
                            1 << (k % 64)
                        } else {
                            0
                        };
                    } else if word == target_word {
                        removed &= !(1 << (k % 64));
                    }
                    while removed != 0 {
                        let bit = 1 << removed.trailing_zeros();
                        removed &= removed - 1;
                        self.clear_reason();
                        self.reason_edge(e);
                        self.reason_segment(r);
                        if !self.remove_label(r, target_word, bit) {
                            return false;
                        }
                    }
                }
            }
        }
        for word in 0..self.words {
            let valid = if word + 1 == self.words && self.m.labels % 64 != 0 {
                (1 << (self.m.labels % 64)) - 1
            } else {
                u64::MAX
            };
            let mut excluded = valid
                & !self.domains[r * self.words + word]
                & !self.label_no[v * self.words + word];
            while excluded != 0 {
                let k = word * 64 + excluded.trailing_zeros() as usize;
                excluded &= excluded - 1;
                let e = self.label_atom(v, k);
                if self.edge[e] == UNKNOWN && !self.o.eager_reasons {
                    let root_atom = self.label_atom(r, k);
                    self.pending_native = Some(AssignmentReason::LabelExclusion {
                        segment: self.segment_versions[r],
                        before: self.assigned.len(),
                        proof: self.label_proofs[r * self.m.labels + k].clone(),
                        atom: (self.edge[root_atom] == NO).then_some(root_atom),
                    });
                } else {
                    self.clear_reason();
                    self.reason_segment(r);
                    self.reason_exclusion(r, k);
                }
                if !self.assign(e, NO) {
                    return false;
                }
            }
        }
        if self.active(v) {
            if let Some((word, bit)) = self.singleton(r) {
                let k = word * 64 + bit.trailing_zeros() as usize;
                let e = self.label_atom(v, k);
                if self.edge[e] != LINE {
                    self.clear_reason();
                    self.reason_root(r);
                    self.reason_cell(v);
                    if !self.assign(e, LINE) {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn true_lit(&self, e: usize) -> i32 {
        debug_assert_ne!(self.edge[e], UNKNOWN);
        if self.edge[e] == LINE {
            e as i32 + 1
        } else {
            -(e as i32 + 1)
        }
    }
    pub(super) fn lit_value(&self, l: i32) -> u8 {
        let s = self.edge[var(l)];
        if s == UNKNOWN {
            UNKNOWN
        } else if (s == LINE) == (l > 0) {
            LINE
        } else {
            NO
        }
    }
    pub(super) fn reason_literals(&self) -> Vec<i32> {
        let mut lits = vec![];
        for (k, &bits) in self.reason.iter().enumerate() {
            let mut bits = bits;
            while bits != 0 {
                let e = k * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                debug_assert!(e < self.m.edges.len() && self.edge[e] != UNKNOWN);
                lits.push(self.true_lit(e));
            }
        }
        lits.extend(self.aux_reason.iter().map(|&e| self.true_lit(e)));
        lits
    }
    fn bump_clause(&mut self, c: usize) {
        self.clauses[c].activity += self.clause_increment;
        if self.clauses[c].activity > 1e20 {
            for c in &mut self.clauses {
                c.activity *= 1e-20;
            }
            self.clause_increment *= 1e-20;
        }
    }
    #[cfg(test)]
    fn antecedents(&mut self, e: usize) -> Option<Vec<i32>> {
        let mut out = vec![];
        self.antecedents_into(e, &mut out).then_some(out)
    }
    fn antecedents_into(&mut self, e: usize, out: &mut Vec<i32>) -> bool {
        out.clear();
        match &self.reasons[e] {
            AssignmentReason::Decision => return false,
            AssignmentReason::Native(range) => {
                out.extend_from_slice(&self.reason_store[range.clone()])
            }
            AssignmentReason::LabelExclusion {
                segment,
                before,
                proof,
                atom,
            } => {
                self.reason_stack.clear();
                self.reason_stack.push(*segment);
                // Nodes are immutable snapshots; later unions cannot enter this proof.
                while let Some(node) = self.reason_stack.pop() {
                    if node == NONE {
                        continue;
                    }
                    let (left, right, edge) = self.segment_nodes[node];
                    debug_assert!(self.assignment_pos[edge] < *before);
                    debug_assert_eq!(self.edge[edge], LINE);
                    if self.levels[edge] != 0 {
                        out.push(self.true_lit(edge));
                    }
                    if left != NONE {
                        self.reason_stack.push(left);
                    }
                    if right != NONE {
                        self.reason_stack.push(right);
                    }
                }
                let atom_fact = atom.map(|v| self.true_lit(v));
                let facts: &[i32] = if let Some(lit) = &atom_fact {
                    std::slice::from_ref(lit)
                } else {
                    proof.as_ref()
                };
                for &lit in facts {
                    let v = var(lit);
                    debug_assert!(self.assignment_pos[v] < *before);
                    if v < self.m.edges.len() && self.levels[v] != 0 {
                        out.push(self.true_lit(v));
                    }
                }
                // Preserve the eager bitset order, followed by historical atom order.
                out.sort_unstable_by_key(|&l| var(l));
                out.dedup();
                for &lit in facts {
                    let v = var(lit);
                    if v > self.m.edges.len() && self.levels[v] != 0 && !out.contains(&lit) {
                        debug_assert_eq!(self.lit_value(lit), LINE);
                        out.push(lit);
                    }
                }
                self.stats.reason_replays += 1;
                self.stats.replay_literals += out.len() as u64;
            }
            AssignmentReason::Clause(c) => {
                out.extend(
                    self.clauses[*c]
                        .lits
                        .iter()
                        .filter(|&&l| var(l) != e)
                        .map(|&l| -l),
                );
            }
        }
        true
    }
    fn add_cdcl_clause(
        &mut self,
        lits: Vec<i32>,
        lbd: usize,
        learnt: bool,
        blocker: bool,
    ) -> usize {
        debug_assert!(lits.len() >= 2);
        let c = self.clauses.len();
        self.watches[watch(lits[0])].push(c);
        self.watches[watch(lits[1])].push(c);
        self.clauses.push(Clause {
            lits,
            lbd,
            activity: self.clause_increment,
            learnt,
            blocker,
            deleted: false,
        });
        if learnt {
            self.stats.learnt_db += 1;
            self.stats.peak_learnt_db = self.stats.peak_learnt_db.max(self.stats.learnt_db);
        }
        c
    }
    fn enqueue_clause(&mut self, l: i32, c: usize) -> bool {
        self.clear_reason();
        if self.lit_value(l) == NO {
            self.bump_clause(c);
            for i in 0..self.clauses[c].lits.len() {
                self.reason_edge(var(self.clauses[c].lits[i]));
            }
            return false;
        }
        if self.lit_value(l) == LINE {
            return true;
        }
        debug_assert!(self.clauses[c]
            .lits
            .iter()
            .all(|&q| var(q) == var(l) || self.lit_value(q) == NO));
        self.pending_clause = Some(c);
        let ok = self.assign(var(l), if l > 0 { LINE } else { NO });
        self.pending_clause = None;
        if !ok {
            self.reason_edge(var(l));
        }
        ok
    }
    #[cfg(test)]
    pub(super) fn propagate_watches(&mut self) -> bool {
        while self.qhead < self.assigned.len() {
            if !self.propagate_one_watch() {
                return false;
            }
        }
        true
    }
    pub(super) fn skip_empty_watches(&mut self) {
        while self.qhead < self.assigned.len() {
            let e = self.assigned[self.qhead];
            if !self.watches[watch(-self.true_lit(e))].is_empty() {
                break;
            }
            self.qhead += 1;
        }
    }
    pub(super) fn propagate_one_watch(&mut self) -> bool {
        if self.qhead < self.assigned.len() {
            let e = self.assigned[self.qhead];
            self.qhead += 1;
            let false_lit = -self.true_lit(e);
            let wi = watch(false_lit);
            let mut pending = std::mem::take(&mut self.watches[wi]);
            let mut kept = 0;
            let mut i = 0;
            while i < pending.len() {
                let c = pending[i];
                i += 1;
                if self.clauses[c].deleted {
                    continue;
                }
                if self.clauses[c].lits[0] == false_lit {
                    self.clauses[c].lits.swap(0, 1);
                }
                debug_assert_eq!(self.clauses[c].lits[1], false_lit);
                let other = self.clauses[c].lits[0];
                if self.lit_value(other) == LINE {
                    pending[kept] = c;
                    kept += 1;
                    continue;
                }
                let replacement = (2..self.clauses[c].lits.len())
                    .find(|&j| self.lit_value(self.clauses[c].lits[j]) != NO);
                if let Some(j) = replacement {
                    self.clauses[c].lits.swap(1, j);
                    self.watches[watch(self.clauses[c].lits[1])].push(c);
                    continue;
                }
                pending[kept] = c;
                kept += 1;
                if !self.enqueue_clause(other, c) {
                    let remaining = pending.len() - i;
                    pending.copy_within(i.., kept);
                    pending.truncate(kept + remaining);
                    debug_assert!(self.watches[wi].is_empty());
                    self.watches[wi] = pending;
                    return false;
                }
            }
            pending.truncate(kept);
            debug_assert!(self.watches[wi].is_empty());
            self.watches[wi] = pending;
        }
        true
    }
    // Iterative recursive minimization: failed traversals roll back their seen marks.
    fn lit_redundant(
        &mut self,
        e: usize,
        abstract_levels: u32,
        stack: &mut Vec<usize>,
        touched: &mut Vec<usize>,
        why: &mut Vec<i32>,
    ) -> bool {
        stack.clear();
        stack.push(e);
        touched.clear();
        while let Some(v) = stack.pop() {
            if !self.antecedents_into(v, why) {
                for &v in touched.iter() {
                    self.seen[v] = false;
                }
                return false;
            }
            for &q in why.iter() {
                let v = var(q);
                if self.levels[v] == 0 || self.seen[v] {
                    continue;
                }
                if matches!(self.reasons[v], AssignmentReason::Decision)
                    || abstract_levels & (1 << (self.levels[v] & 31)) == 0
                {
                    for &v in touched.iter() {
                        self.seen[v] = false;
                    }
                    return false;
                }
                self.seen[v] = true;
                touched.push(v);
                stack.push(v);
            }
        }
        true
    }
    fn analyze(&mut self) -> (Vec<i32>, usize, usize) {
        self.seen.fill(false);
        let mut learnt = vec![0];
        let mut why = self.reason_literals();
        // Native conflicts can be discovered after unrelated later assignments.
        let conflict_level = why.iter().map(|&l| self.levels[var(l)]).max().unwrap_or(0);
        if conflict_level == 0 {
            return (vec![], 0, 0);
        }
        let mut paths = 0;
        let mut index = self.assigned.len();
        loop {
            for &q in &why {
                let v = var(q);
                if self.seen[v] || self.levels[v] == 0 {
                    continue;
                }
                self.seen[v] = true;
                self.bump(v);
                if self.levels[v] == conflict_level {
                    paths += 1;
                } else {
                    learnt.push(-q);
                }
            }
            let p = loop {
                index -= 1;
                let v = self.assigned[index];
                if self.seen[v] {
                    break v;
                }
            };
            self.seen[p] = false;
            paths -= 1;
            if paths == 0 {
                learnt[0] = -self.true_lit(p);
                break;
            }
            if let AssignmentReason::Clause(c) = self.reasons[p] {
                self.bump_clause(c);
            }
            assert!(
                self.antecedents_into(p, &mut why),
                "non-UIP assignment must have a reason"
            );
            debug_assert!(why
                .iter()
                .all(|&l| self.lit_value(l) == LINE && self.assigned[..index].contains(&var(l))));
        }
        let abstract_levels = learnt
            .iter()
            .skip(1)
            .fold(0u32, |a, &l| a | (1 << (self.levels[var(l)] & 31)));
        let mut out = vec![learnt[0]];
        let mut stack = vec![];
        let mut touched = vec![];
        for &l in learnt.iter().skip(1) {
            if !self.lit_redundant(var(l), abstract_levels, &mut stack, &mut touched, &mut why) {
                out.push(l);
            }
        }
        let mut levels: Vec<_> = out.iter().map(|&l| self.levels[var(l)]).collect();
        levels.sort_unstable();
        levels.dedup();
        let lbd = levels.len();
        let bt = if out.len() > 1 {
            let j = (1..out.len())
                .max_by_key(|&i| self.levels[var(out[i])])
                .unwrap();
            out.swap(1, j);
            self.levels[var(out[1])]
        } else {
            0
        };
        (out, bt, lbd)
    }
    fn cancel_until(&mut self, level: usize) {
        if self.level <= level {
            return;
        }
        let mark = self.trail_lim[level];
        self.undo(mark);
        self.trail_lim.truncate(level);
        self.level = level;
    }
    fn reduce_db(&mut self) {
        self.stats.reductions += 1;
        let mut locked = vec![false; self.clauses.len()];
        for &e in &self.assigned {
            if let AssignmentReason::Clause(c) = self.reasons[e] {
                locked[c] = true;
            }
        }
        let mut candidates: Vec<_> = (0..self.clauses.len())
            .filter(|&c| self.clauses[c].learnt && !self.clauses[c].deleted)
            .collect();
        candidates.sort_unstable_by(|&a, &b| {
            self.clauses[b].lbd.cmp(&self.clauses[a].lbd).then_with(|| {
                self.clauses[a]
                    .activity
                    .total_cmp(&self.clauses[b].activity)
            })
        });
        for &c in candidates.iter().take(candidates.len() / 2) {
            let cl = &mut self.clauses[c];
            if cl.lbd > 2 && cl.lits.len() > 2 && !locked[c] {
                cl.deleted = true;
            }
        }
        self.collect_clauses();
    }
    fn simplify_cdcl(&mut self) {
        debug_assert_eq!(self.level, 0);
        let mut locked = vec![false; self.clauses.len()];
        for &e in &self.assigned {
            if let AssignmentReason::Clause(c) = self.reasons[e] {
                locked[c] = true;
            }
        }
        for c in 0..self.clauses.len() {
            if !locked[c]
                && self.clauses[c]
                    .lits
                    .iter()
                    .any(|&l| self.lit_value(l) == LINE)
            {
                self.clauses[c].deleted = true;
            }
        }
        self.collect_clauses();
    }
    // Compact references as well as watches: deleted vectors must not grow forever.
    fn collect_clauses(&mut self) {
        let mut mapping = vec![NONE; self.clauses.len()];
        let mut kept = vec![];
        for (i, c) in self.clauses.drain(..).enumerate() {
            if c.deleted {
                self.stats.deleted_clauses += 1;
                if c.learnt {
                    self.stats.learnt_db -= 1;
                }
            } else {
                mapping[i] = kept.len();
                kept.push(c);
            }
        }
        self.clauses = kept;
        for &e in &self.assigned {
            if let AssignmentReason::Clause(ref mut c) = self.reasons[e] {
                *c = mapping[*c];
                debug_assert_ne!(*c, NONE);
            }
        }
        for w in &mut self.watches {
            w.clear();
        }
        for (i, c) in self.clauses.iter().enumerate() {
            self.watches[watch(c.lits[0])].push(i);
            self.watches[watch(c.lits[1])].push(i);
        }
    }
    fn check_learnt(&self, lits: &[i32]) {
        if self.o.check_learnts {
            for model in &self.learnt_models {
                if self.clauses.iter().any(|c| {
                    c.blocker && !c.lits.iter().any(|&l| (model[var(l)] == LINE) == (l > 0))
                }) {
                    continue;
                }
                assert!(
                    lits.iter().any(|&l| (model[var(l)] == LINE) == (l > 0)),
                    "learnt clause excludes an independent solution: {lits:?}"
                );
            }
        }
    }
    fn independent_models(&self, fixed: &[(usize, u8)]) -> Vec<Vec<u8>> {
        let mut p = Problem::new(self.m.h, self.m.w, None);
        for v in 0..self.m.clue.len() {
            if self.m.clue[v] != 0 {
                p[(v / self.m.w, v % self.m.w)] = Some(self.m.clue[v] as i32);
            }
        }
        crate::independent::models(&p, self.o)
            .into_iter()
            .filter(|model| fixed.iter().all(|&(e, v)| model[e] == v))
            .map(|mut model| {
                if self.o.label_literals {
                    let ne = model.len();
                    model.push(NO);
                    let mut labels = vec![0; self.m.clue.len()];
                    for v in 0..labels.len() {
                        if self.m.clue[v] == 0 {
                            continue;
                        }
                        let mut stack = vec![v];
                        labels[v] = self.m.clue[v];
                        while let Some(a) = stack.pop() {
                            for &e in &self.m.adjacent[a] {
                                if e == ne || model[e] != LINE {
                                    continue;
                                }
                                let (u, w) = self.m.edges[e];
                                let b = if u == a { w } else { u };
                                if labels[b] == 0 {
                                    labels[b] = labels[a];
                                    stack.push(b);
                                }
                            }
                        }
                    }
                    for label in labels {
                        for k in 0..self.m.labels {
                            model.push(if label == k + 1 { LINE } else { NO });
                        }
                    }
                }
                model
            })
            .collect()
    }
    pub(super) fn run_cdcl(mut self, fixed: &[(usize, u8)]) -> Stats {
        self.cdcl = true;
        if self.o.label_literals {
            let nv = self.m.edges.len() + 1 + self.m.clue.len() * self.m.labels;
            self.edge.resize(nv, UNKNOWN);
            self.levels.resize(nv, 0);
            self.assignment_pos.resize(nv, NONE);
            self.reasons.resize(nv, AssignmentReason::Decision);
            self.activity.resize(nv, 0.);
            self.position.resize(nv, NONE);
            self.seen.resize(nv, false);
            self.phase.resize(nv, NO);
            self.watches.resize(2 * nv, vec![]);
        }
        if self.o.check_learnts {
            self.learnt_models = self.independent_models(fixed);
        }
        for c in &self.m.clauses {
            self.add_cdcl_clause(c.clone(), 0, false, false);
        }
        if !self.initialize(fixed) {
            self.stats.conflicts += 1;
            self.stats.complete = true;
            return self.stats;
        }
        let mut recent = VecDeque::new();
        let mut trails = VecDeque::new();
        let mut lbd_sum = 0u64;
        let mut analyzed = 0u64;
        let var_decay = 0.95;
        let mut trail_sum = 0usize;
        let mut recent_sum = 0usize;
        let mut reduce_at = 2000;
        let mut reduce_interval = 2000;
        let mut simplify_at = 0;
        let mut ok = true;
        loop {
            if self.interrupted() {
                break;
            }
            if !ok || !self.propagate() {
                self.stats.conflicts += 1;
                if self.level == 0 {
                    self.stats.complete = true;
                    break;
                }
                let (learnt, bt, lbd) = self.analyze();
                if learnt.is_empty() {
                    self.stats.complete = true;
                    break;
                }
                self.check_learnt(&learnt);
                self.stats.learnts += 1;
                self.stats.learnt_literals += learnt.len() as u64;
                self.stats
                    .lbd_histogram
                    .resize(self.stats.lbd_histogram.len().max(lbd + 1), 0);
                self.stats.lbd_histogram[lbd] += 1;
                analyzed += 1;
                lbd_sum += lbd as u64;
                if trails.len() == 5000 {
                    trail_sum -= trails.pop_front().unwrap();
                }
                trails.push_back(self.assigned.len());
                trail_sum += self.assigned.len();
                if analyzed > 10000
                    && recent.len() == 50
                    && self.assigned.len() as f64 > 1.4 * (trail_sum as f64 / trails.len() as f64)
                {
                    recent.clear();
                    recent_sum = 0;
                }
                if recent.len() == 50 {
                    recent_sum -= recent.pop_front().unwrap();
                }
                recent.push_back(lbd);
                recent_sum += lbd;
                if self.level > bt + 1 {
                    self.stats.backjumps += 1;
                    self.stats.skipped_levels += (self.level - bt - 1) as u64;
                }
                self.cancel_until(bt);
                ok = if learnt.len() == 1 {
                    self.clear_reason();
                    self.assign(var(learnt[0]), if learnt[0] > 0 { LINE } else { NO })
                } else {
                    let l = learnt[0];
                    let c = self.add_cdcl_clause(learnt, lbd, true, false);
                    self.enqueue_clause(l, c)
                };
                self.increment /= var_decay;
                self.clause_increment /= 0.999;
                if self.increment > 1e100 {
                    for a in &mut self.activity {
                        *a *= 1e-100;
                    }
                    self.increment *= 1e-100;
                }
                continue;
            }
            ok = true;
            if self.o.restarts
                && self.level > 0
                && recent.len() == 50
                && recent_sum as f64 / 50. * 0.8 > lbd_sum as f64 / analyzed as f64
            {
                self.cancel_until(0);
                self.stats.restarts += 1;
                recent.clear();
                recent_sum = 0;
                continue;
            }
            if self.stats.conflicts >= reduce_at {
                self.reduce_db();
                reduce_at = next_reduction(self.stats.conflicts, &mut reduce_interval);
            }
            if self.level == 0 && self.assigned.len() > simplify_at {
                simplify_at = self.assigned.len();
                self.simplify_cdcl();
            }
            let Some(e) = self.choose() else {
                self.stats.solutions += 1;
                if self.o.check_learnts {
                    self.learnt_models.retain(|m| {
                        self.m
                            .edges
                            .iter()
                            .enumerate()
                            .any(|(e, _)| m[e] != self.edge[e])
                    });
                }
                let old = self.total.fetch_add(1, Ordering::Relaxed);
                if old + 1 >= self.o.max_solutions {
                    self.cancel.store(true, Ordering::Relaxed);
                    break;
                }
                // Retain blockers across all restarts. A blocker excludes exactly one edge model.
                let mut block: Vec<_> =
                    (0..self.m.edges.len()).map(|e| -self.true_lit(e)).collect();
                block.sort_by_key(|&l| std::cmp::Reverse(self.levels[var(l)]));
                if self.level == 0 {
                    self.stats.complete = true;
                    break;
                }
                self.cancel_until(0);
                if block.len() >= 2 {
                    let c = self.add_cdcl_clause(block, 0, false, true);
                    self.qhead = 0;
                    let _ = c;
                } else {
                    unreachable!("non-root model has at least one edge");
                }
                continue;
            };
            self.stats.decisions += 1;
            self.trail_lim.push(self.trail.len());
            self.level += 1;
            self.stats.maximum_depth = self.stats.maximum_depth.max(self.level);
            let value = match self.o.phase {
                Phase::Line => LINE,
                Phase::NoLine => NO,
                Phase::Saved => self.phase[e],
            };
            self.clear_reason();
            ok = self.assign(e, value);
            if let AssignmentReason::Native(ref why) = self.reasons[e] {
                self.stats.reason_count -= 1;
                self.stats.reason_literals -= why.len() as u64;
            }
            self.reasons[e] = AssignmentReason::Decision;
        }
        self.stats.learnt_db = self.clauses.iter().filter(|c| c.learnt).count();
        self.stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Problem, Options) {
        (
            Problem::new(3, 3, None),
            Options {
                label_literals: false,
                ..Options::default()
            },
        )
    }
    #[test]
    fn lazy_segment_reason_ignores_later_merges_and_survives_undo() {
        let (p, o) = fixture();
        let m = Model::new(&p, &o);
        let mut s = Search::new(
            &m,
            &o,
            None,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
        );
        s.cdcl = true;
        s.level = 1;
        assert!(s.assign(0, LINE));
        s.pending_native = Some(AssignmentReason::LabelExclusion {
            segment: s.segment_versions[s.root(0)],
            before: s.assigned.len(),
            proof: Rc::new(vec![]),
            atom: None,
        });
        assert!(s.assign(2, NO));
        assert_eq!(s.antecedents(2), Some(vec![1]));
        let mark = s.trail.len();
        s.clear_reason();
        assert!(s.assign(1, LINE));
        assert!(s.assign(6, LINE));
        assert_eq!(s.antecedents(2), Some(vec![1]));
        s.undo(mark);
        assert_eq!(s.antecedents(2), Some(vec![1]));
        s.undo(0);
        assert!(matches!(s.reasons[2], AssignmentReason::Decision));
    }

    #[test]
    fn label_masks_cover_multiple_words_and_empty_label_sets() {
        let mut p = Problem::new(2, 65, None);
        for x in 0..65 {
            p[(0, x)] = Some((x + 1) as i32);
            p[(1, x)] = Some((x + 1) as i32);
        }
        for eager in [false, true] {
            let o = Options {
                eager_reasons: eager,
                ..Options::default()
            };
            let s = solve(&p, &o);
            assert_eq!(s.solutions, 1);
            assert!(s.complete);
        }
        let p = Problem::new(3, 3, None);
        let s = solve(&p, &Options::default());
        assert_eq!(s.solutions, 1);
        assert!(s.complete);
    }

    #[test]
    fn glucose_reduction_thresholds() {
        let mut interval = 2000;
        for (conflicts, expected) in [(2000, 4600), (4600, 7800), (7800, 11600), (11600, 16000)] {
            assert_eq!(next_reduction(conflicts, &mut interval), expected);
        }
        let mut interval = 2000;
        assert_eq!(next_reduction(5100, &mut interval), 6900);
    }
    #[test]
    fn uip_recursively_minimizes_and_asserts() {
        let (p, o) = fixture();
        let m = Model::new(&p, &o);
        let mut s = Search::new(
            &m,
            &o,
            None,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
        );
        s.cdcl = true;
        s.trail_lim.push(s.trail.len());
        s.level = 1;
        s.clear_reason();
        assert!(s.assign(0, NO));
        s.reasons[0] = AssignmentReason::Decision;
        s.clear_reason();
        s.reason_edge(0);
        assert!(s.assign(1, NO));
        s.trail_lim.push(s.trail.len());
        s.level = 2;
        s.clear_reason();
        assert!(s.assign(2, NO));
        s.reasons[2] = AssignmentReason::Decision;
        s.clear_reason();
        s.reason_edge(2);
        assert!(s.assign(3, NO));
        s.clear_reason();
        for e in 0..4 {
            s.reason_edge(e);
        }
        let (learnt, bt, lbd) = s.analyze();
        assert_eq!(learnt, vec![3, 1]);
        assert_eq!(bt, 1);
        assert_eq!(lbd, 2);
        assert!(s.activity[..4].iter().all(|&a| a > 0.));
        s.cancel_until(bt);
        let c = s.add_cdcl_clause(learnt, lbd, true, false);
        assert!(s.enqueue_clause(3, c));
        assert_eq!(s.edge[2], LINE);
        assert_eq!(s.levels[2], 1);
    }
    #[test]
    fn watches_survive_undo_reduction_and_compaction() {
        let (p, o) = fixture();
        let m = Model::new(&p, &o);
        let mut s = Search::new(
            &m,
            &o,
            None,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicUsize::new(0)),
        );
        s.cdcl = true;
        s.add_cdcl_clause(vec![1, 2, 3], 3, true, false);
        let binary = s.add_cdcl_clause(vec![4, 5], 8, true, false);
        let glue = s.add_cdcl_clause(vec![6, 7, 8], 2, true, false);
        let locked = s.add_cdcl_clause(vec![9, 10, 11], 9, true, false);
        s.level = 1;
        s.trail_lim.push(0);
        for e in [9, 10] {
            s.clear_reason();
            assert!(s.assign(e, NO));
        }
        assert!(s.enqueue_clause(9, locked));
        let protected = [
            s.clauses[binary].lits.clone(),
            s.clauses[glue].lits.clone(),
            s.clauses[locked].lits.clone(),
        ];
        for _ in 0..6 {
            s.add_cdcl_clause(vec![1, 2, 3], 20, true, false);
        }
        s.reduce_db();
        assert!(s.stats.deleted_clauses > 0);
        for lits in protected {
            assert!(s.clauses.iter().any(|c| c.lits == lits));
        }
        s.cancel_until(0);
        s.level = 1;
        s.trail_lim.push(0);
        for e in [0, 1] {
            s.clear_reason();
            assert!(s.assign(e, NO));
        }
        assert!(s.propagate_watches());
        assert_eq!(s.edge[2], LINE);
        s.clear_reason();
        assert!(s.assign(3, NO));
        assert!(s.propagate_watches());
        assert_eq!(s.edge[4], LINE);
    }
}
