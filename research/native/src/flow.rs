//! Feasible lower-bound circulation and residual SCC filtering for grid degrees.
//! Optional vertices relax {0,2} to [0,2]; every deduction is therefore necessary.
#[derive(Clone, Copy)]
struct Arc {
    to: usize,
    capacity: i32,
}
pub(crate) struct Flow {
    adj: Vec<Vec<usize>>,
    arcs: Vec<Arc>,
    level: Vec<i32>,
    cursor: Vec<usize>,
}
impl Flow {
    pub fn new(n: usize) -> Self {
        Self {
            adj: vec![vec![]; n],
            arcs: vec![],
            level: vec![-1; n],
            cursor: vec![0; n],
        }
    }
    pub fn add(&mut self, a: usize, b: usize, c: i32) -> usize {
        let e = self.arcs.len();
        self.arcs.push(Arc { to: b, capacity: c });
        self.arcs.push(Arc { to: a, capacity: 0 });
        self.adj[a].push(e);
        self.adj[b].push(e + 1);
        e
    }
    fn push(&mut self, a: usize, sink: usize, limit: i32) -> i32 {
        if a == sink {
            return limit;
        }
        while self.cursor[a] < self.adj[a].len() {
            let e = self.adj[a][self.cursor[a]];
            let arc = self.arcs[e];
            if arc.capacity > 0 && self.level[arc.to] == self.level[a] + 1 {
                let sent = self.push(arc.to, sink, limit.min(arc.capacity));
                if sent > 0 {
                    self.arcs[e].capacity -= sent;
                    self.arcs[e ^ 1].capacity += sent;
                    return sent;
                }
            }
            self.cursor[a] += 1;
        }
        0
    }
    pub fn max_flow(&mut self, source: usize, sink: usize) -> i32 {
        let mut total = 0;
        loop {
            self.level.fill(-1);
            self.level[source] = 0;
            let mut queue = vec![source];
            let mut i = 0;
            while i < queue.len() {
                let a = queue[i];
                i += 1;
                for &e in &self.adj[a] {
                    let arc = self.arcs[e];
                    if arc.capacity > 0 && self.level[arc.to] < 0 {
                        self.level[arc.to] = self.level[a] + 1;
                        queue.push(arc.to);
                    }
                }
            }
            if self.level[sink] < 0 {
                return total;
            }
            self.cursor.fill(0);
            loop {
                let sent = self.push(source, sink, i32::MAX);
                if sent == 0 {
                    break;
                }
                total += sent;
            }
        }
    }
    pub fn used(&self, e: usize) -> bool {
        self.arcs[e ^ 1].capacity > 0
    }
    pub fn components(&self, n: usize) -> Vec<usize> {
        fn visit(f: &Flow, a: usize, n: usize, seen: &mut [bool], order: &mut Vec<usize>) {
            seen[a] = true;
            for &e in &f.adj[a] {
                let b = f.arcs[e].to;
                if b < n && f.arcs[e].capacity > 0 && !seen[b] {
                    visit(f, b, n, seen, order);
                }
            }
            order.push(a);
        }
        fn reverse(f: &Flow, a: usize, n: usize, component: usize, out: &mut [usize]) {
            out[a] = component;
            for &e in &f.adj[a] {
                let b = f.arcs[e].to;
                if b < n && f.arcs[e ^ 1].capacity > 0 && out[b] == usize::MAX {
                    reverse(f, b, n, component, out);
                }
            }
        }
        let mut order = vec![];
        let mut seen = vec![false; n];
        for a in 0..n {
            if !seen[a] {
                visit(self, a, n, &mut seen, &mut order);
            }
        }
        let mut out = vec![usize::MAX; n];
        let mut c = 0;
        for a in order.into_iter().rev() {
            if out[a] == usize::MAX {
                reverse(self, a, n, c, &mut out);
                c += 1;
            }
        }
        out
    }
}
