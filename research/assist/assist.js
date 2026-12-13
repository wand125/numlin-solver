// 辺はプレイヤーと同じ "小-大"。推論中だけ格子ごとの通し番号で扱う。
globalThis.NumlinAssist = (() => {
  "use strict";
  const LINE = 1, CROSS = -1;
  const reasons = {
    R1: ["数字マスから出る線は1本なので、残りの向きは通れません。", "数字マスから出られるのは、この向きだけです。"],
    R2: ["このマスにはすでに2本の線があるので、ほかの向きは通れません。", "全マス通過なので、このマスは残った2方向に線が通ります。"],
    R3: ["同じ線が隣り合うと近道の別解ができるので、ここは通れません。"],
    R4: ["違う数字の線どうしはつながりません。"],
    R5: [null, "同じ数字の線が隣り合ったので、ここでつながります。"],
    R7: ["こちらへ進むと、同じ数字のもう一方の端に届きません。"],
    R9: [null, "隣の2×2でUターンを避けて全マスを通るには、この辺が必要です。"],
    trial: ["ここに線を引くと仮定すると行き詰まるので、通れません。", "ここを通れないと仮定すると行き詰まるので、線が通ります。"],
  };
  const grids = new Map();
  function grid(w, h) {
    const id = w + "x" + h;
    if (grids.has(id)) return grids.get(id);
    const n = w * h, adj = Array.from({ length: n }, () => []);
    const a = [], b = [], keys = [], index = new Map();
    function edge(u, v) {
      const i = a.length, k = u + "-" + v;
      a.push(u); b.push(v); keys.push(k); index.set(k, i);
      adj[u].push(i); adj[v].push(i);
    }
    for (let u = 0; u < n; u++) {
      if (u % w + 1 < w) edge(u, u + 1);
      if (u + w < n) edge(u, u + w);
    }
    // reachable の作業領域は一回の呼び出し内で使い切り、同じサイズの盤で再利用する。
    const g = { n, adj, a, b, keys, index, counts: Uint8Array.from(adj, es => es.length),
      region: new Int32Array(n), queue: new Int32Array(n), usable: new Uint8Array(n + 1) };
    grids.set(id, g);
    return g;
  }

  function move(g, i, state, rule) {
    const line = state === LINE;
    return { edge: g.keys[i], a: g.a[i], b: g.b[i], line, rule, reason: reasons[rule][+line] };
  }

  class Board {
    constructor(p) {
      const g = this.g = grid(p.w, p.h);
      this.clues = p.clues;
      this.cover = p.rule !== "空きマスあり";
      this.pairs = [];
      const first = new Map();
      this.state = new Int8Array(g.keys.length);
      this.used = new Uint8Array(g.n);
      this.available = g.counts.slice(); // 線と未定の合計
      // 成分の全マスを next で環状につなぎ、併合時は小さい側だけ所属を書き換える。
      this.root = new Int32Array(g.n);
      this.next = new Int32Array(g.n);
      this.size = new Int32Array(g.n).fill(1);
      this.label = Int32Array.from(p.clues);
      this.cells = [];
      this.groups = new Set();
      this.error = null;
      this.steps = [];
      for (let c = 0; c < g.n; c++) {
        this.root[c] = this.next[c] = c;
        this.cells.push(c);
        const num = p.clues[c];
        if (!num) continue;
        this.groups.add(c);
        if (first.has(num)) this.pairs.push([first.get(num), c]);
        else first.set(num, c);
      }
    }

    // 不動点に達した盤から毎回始める。仮定は一段だけなので、配列は使い回せる。
    fork(t) {
      if (!t) {
        t = Object.create(Board.prototype);
        t.g = this.g; t.clues = this.clues; t.cover = this.cover; t.pairs = this.pairs;
        t.state = this.state.slice(); t.used = this.used.slice(); t.available = this.available.slice();
        t.root = this.root.slice(); t.next = this.next.slice();
        t.size = this.size.slice(); t.label = this.label.slice();
        t.cells = []; t.groups = new Set(); t.steps = null;
      } else {
        t.state.set(this.state); t.used.set(this.used); t.available.set(this.available);
        t.root.set(this.root); t.next.set(this.next);
        t.size.set(this.size); t.label.set(this.label);
        t.cells.length = 0; t.groups.clear();
      }
      t.error = null;
      return t;
    }

    fail(rule, cells, reason) {
      this.error = { rule, cells, reason };
      return false;
    }

    // 他の接点は × も含めて調べる。接点を両方通れば輪、片方だけなら近道になる。
    otherContact(r, s, edge) {
      if (this.size[r] > this.size[s]) { const t = r; r = s; s = t; }
      const { adj, a, b } = this.g;
      let c = r;
      do {
        for (const i of adj[c]) {
          if (i !== edge && this.root[a[i] + b[i] - c] === s) return i;
        }
        c = this.next[c];
      } while (c !== r);
      return -1;
    }

    join(i, u, v) {
      let r = this.root[u], s = this.root[v];
      if (r === s) return this.fail("R3", [u, v], "線が輪になっています。");
      if (this.label[r] && this.label[s] && this.label[r] !== this.label[s])
        return this.fail("R4", [u, v], "違う数字どうしがつながっています。");
      for (const c of [u, v]) {
        if (this.used[c] >= (this.clues[c] ? 1 : 2))
          return this.fail(this.clues[c] ? "R1" : "R2", [c], "マスから出る線が多すぎます。");
      }
      const j = this.otherContact(r, s, i);
      if (j >= 0) return this.fail("R3", [u, v, this.g.a[j], this.g.b[j]], "同じ線がつながらずに隣り合っています。");
      if (this.size[r] < this.size[s]) { const t = r; r = s; s = t; }
      let c = s;
      do {
        this.root[c] = r;
        c = this.next[c];
      } while (c !== s);
      const after = this.next[r];
      this.next[r] = this.next[s]; this.next[s] = after;
      this.size[r] += this.size[s];
      this.label[r] ||= this.label[s];
      this.used[u]++; this.used[v]++;
      this.groups.delete(s);
      this.groups.add(r);
      return true;
    }

    set(i, state, rule) {
      const u = this.g.a[i], v = this.g.b[i];
      if (this.state[i]) return this.state[i] === state || this.fail("input", [u, v], "線と×が重なっています。");
      if (state === LINE) {
        if (!this.join(i, u, v)) return false;
      } else {
        this.available[u]--; this.available[v]--;
      }
      this.state[i] = state;
      this.cells.push(u, v);
      if (rule && this.steps) this.steps.push(move(this.g, i, state, rule));
      return true;
    }

    degree(c) {
      // 空きを許す参考問題では、まだ線のない白マスを通るとは限らない。
      if (!this.cover && !this.clues[c] && !this.used[c]) return true;
      const need = this.clues[c] ? 1 : 2, rule = this.clues[c] ? "R1" : "R2";
      if (this.available[c] < need) return this.fail(rule, [c], "通れる向きが足りません。");
      if (this.used[c] === this.available[c]) return true;
      const state = this.used[c] === need ? CROSS : this.available[c] === need ? LINE : 0;
      if (state) {
        for (const i of this.g.adj[c]) {
          if (!this.state[i] && !this.set(i, state, rule)) return false;
        }
      }
      return true;
    }

    contacts(r) {
      const { a, b, adj } = this.g;
      let c = r;
      do {
        for (const i of adj[c]) {
          if (this.state[i] === LINE) continue;
          const v = a[i] + b[i] - c, s = this.root[v];
          if (this.label[r] && this.label[r] === this.label[s]) {
            if (this.state[i] === CROSS)
              return this.fail("R5", [c, v], "同じ数字の線が隣り合っていますが、つなげません。");
            // 併合後の成分は改めて調べる。
            return this.set(i, LINE, "R5");
          }
          if (this.state[i] === CROSS) continue;
          if (this.label[r] && this.label[s]) this.set(i, CROSS, "R4");
          else if (this.otherContact(r, s, i) >= 0) this.set(i, CROSS, "R3");
        }
        c = this.next[c];
      } while (c !== r);
      return true;
    }

    reachable() {
      // R6: R4・R5 の後、数字の成分から出る未定辺の先は必ず無ラベル。
      // 未定辺をすべて許しても、両端から同じ無ラベル領域に入れなければ届かない。
      const { a, b, adj, n, region, queue, usable } = this.g;
      region.fill(0);
      usable.fill(0);
      for (let u = 0; u < n; u++) {
        if (region[u] || this.label[this.root[u]]) continue;
        region[u] = u + 1;
        queue[0] = u;
        let end = 1;
        for (let k = 0; k < end; k++) {
          const c = queue[k];
          for (const i of adj[c]) {
            if (this.state[i] === CROSS) continue;
            const v = a[i] + b[i] - c;
            if (region[v] || this.label[this.root[v]]) continue;
            region[v] = u + 1;
            queue[end++] = v;
          }
        }
      }
      const exits = start => {
        const edges = [];
        let c = start;
        do {
          for (const i of adj[c]) if (!this.state[i]) edges.push(i);
          c = this.next[c];
        } while (c !== start);
        return edges;
      };
      // R7: 端から出た後は、他の数字の成分にも、自分の出発点にも入れない。
      // したがって相手側からも入れる領域にしか進めない。
      const area = i => region[a[i]] || region[b[i]];
      const prune = (from, to) => {
        let found = false;
        for (const i of from) {
          const id = area(i);
          if (to.some(j => area(j) === id)) {
            found = true;
            usable[id] = 1;
          } else this.set(i, CROSS, "R7");
        }
        return found;
      };
      for (const [start, goal] of this.pairs) {
        if (this.root[start] === this.root[goal]) continue;
        const left = exits(start), right = exits(goal);
        if (!prune(left, right))
          return this.fail("R6", [start, goal], "同じ数字の両端を結ぶ道が残っていません。");
        prune(right, left);
      }
      // R8: 全マス通過なら、各領域を通る組が少なくとも一つ必要。
      if (this.cover) {
        for (let c = 0; c < n; c++) {
          if (region[c] && !usable[region[c]])
            return this.fail("R8", [c], "この領域を通って結べる数字の組がありません。");
        }
      }
      return true;
    }

    // R9: c が x, y のどちらかに進む 2×2 を見る（対角は z）。
    // x, y がそれぞれ内側の辺を最低1本使うなら、c とつながらない側は z と
    // つながる。もう一方も z とつなぐと U ターンなので、両側とも外の辺が必要。
    squares() {
      if (!this.cover) return true;
      const { adj, a, b, n } = this.g;
      pivot: for (let c = 0; c < n; c++) {
        if (!this.endpoint(c) || this.available[c] - this.used[c] !== 2) continue;
        let x = -1, y;
        for (const i of adj[c]) {
          if (this.state[i]) continue;
          if (x < 0) x = a[i] + b[i] - c;
          else y = a[i] + b[i] - c;
        }
        const z = x + y - c;
        if (z === c) continue;
        if (this.available[x] !== (this.clues[x] ? 2 : 3) ||
            this.available[y] !== (this.clues[y] ? 2 : 3)) continue;
        const outside = [];
        for (const side of [x, y]) {
          let diagonal = false;
          for (const i of adj[side]) {
            if (this.state[i]) continue;
            const v = a[i] + b[i] - side;
            if (v === z) diagonal = true;
            else if (v !== c) outside.push(i);
          }
          if (!diagonal) continue pivot;
        }
        for (const i of outside) if (!this.set(i, LINE, "R9")) return false;
      }
      return true;
    }

    propagate() {
      // 辺が決まると両端の次数、成分が合流すると周囲の接点だけが変わる。
      do {
        while (this.cells.length || this.groups.size) {
          while (this.cells.length) if (!this.degree(this.cells.pop())) return false;
          for (const r of this.groups) {
            this.groups.delete(r);
            if (!this.contacts(r)) return false;
          }
        }
        if (!this.reachable() || !this.squares()) return false;
      } while (this.cells.length);
      return true;
    }

    endpoint(c) {
      return this.clues[c] ? !this.used[c] : this.used[c] === 1;
    }
  }

  const positions = new WeakMap();
  // lines, crosses は入力に含まれない新しい結論だけ。矛盾時は途中の結論も捨てる。
  function deduce(p, edges = [], blocked = []) {
    const result = { lines: new Set(), crosses: new Set(), steps: [], candidates: [], contradiction: null };
    if (p.unique === false) return { ...result, disabled: true };
    const board = new Board(p), g = board.g;
    for (const [input, state] of [[edges, LINE], [blocked, CROSS]]) {
      for (const k of input) {
        const i = g.index.get(k);
        if (i == null) board.fail("input", [], "隣り合わないマスが指定されています。");
        else if (board.set(i, state)) continue;
        result.contradiction = board.error;
        return result;
      }
    }
    if (!board.propagate()) {
      result.contradiction = board.error;
      return result;
    }
    result.steps = board.steps;
    for (const m of board.steps) (m.line ? result.lines : result.crosses).add(m.edge);
    for (let i = 0; i < g.keys.length; i++) {
      if (board.state[i]) continue;
      const u = g.a[i], v = g.b[i];
      if (board.endpoint(u)) result.candidates.push([u, v]);
      if (board.endpoint(v)) result.candidates.push([v, u]);
    }
    positions.set(result, board);
    return result;
  }

  // 一段だけ仮定する。両方が矛盾する場合にはどちらも採用しない。
  function assume(result, limit = 192, timeLimitMs = 500) {
    const board = positions.get(result);
    const out = { step: null, contradiction: result.contradiction, tried: 0 };
    if (!board) return out;
    const g = board.g, buckets = [[], [], [], [], [], []];
    const rank = c => board.endpoint(c) ? board.available[c] - board.used[c] : 5;
    for (let i = 0; i < g.keys.length; i++) {
      if (!board.state[i]) buckets[Math.min(rank(g.a[i]), rank(g.b[i]))].push(i);
    }
    const tested = new Uint8Array(g.keys.length);
    let trial;
    const possible = (i, state) => {
      trial = board.fork(trial);
      return trial.set(i, state) && trial.propagate();
    };
    // カタログの測定は両方に Infinity を渡し、時計を参照しない。
    const until = timeLimitMs === Infinity ? Infinity : performance.now() + timeLimitMs;
    for (const bucket of buckets) {
      for (const i of bucket) {
        if (tested[i]) continue;
        if (out.tried >= limit || (until !== Infinity && performance.now() >= until)) return out;
        out.tried++;
        const closed = possible(i, CROSS);
        // × の候補を既に確保していて、この辺も × にできるなら、線の仮定で
        // それを上回る一手は得られない。2択の端だけは下の同値判定に両方が要る。
        if (closed && out.step && bucket !== buckets[2]) continue;
        const open = possible(i, LINE);
        if (!open && !closed) {
          out.step = null;
          out.contradiction = { rule: "trial", cells: [g.a[i], g.b[i]], reason: "線と×のどちらを仮定しても行き詰まります。" };
          return out;
        }
        if (!closed) { out.step = move(g, i, LINE, "trial"); return out; }
        if (!open) {
          out.step ??= move(g, i, CROSS, "trial");
          continue;
        }
        // 残り2方向の端では、一方の線／×が他方の×／線と同値。
        // どちらの仮定でも矛盾しなかったら同じ2通りは調べ直さない。
        for (const c of [g.a[i], g.b[i]]) {
          if (rank(c) === 2) for (const j of g.adj[c]) tested[j] = 1;
        }
      }
    }
    return out;
  }
  return { deduce, assume };
})();

if (typeof module !== "undefined" && module.exports) module.exports = NumlinAssist;

// ここからはプレイヤー用。元のスクリプトと同じページのグローバル束縛を使う。
if (typeof document !== "undefined" && typeof draw === "function") (() => {
  "use strict";
  const bar = document.createElement("div");
  bar.id = "assistBar";
  bar.className = "bar";
  bar.setAttribute("role", "group");
  bar.setAttribute("aria-label", "解答の補助");
  bar.innerHTML = `
    <label class="meta"><input type="checkbox" id="assist">補助</label>
    <label class="meta"><input type="checkbox" id="candidates">候補</label>
    <span class="bar">
      <button type="button" id="assistApply">決まる線を引く</button>
      <button type="button" id="assistNext">次の一手</button>
    </span>
    <span class="meta" id="assistNote" hidden>唯一解ではないため、補助は使えません。</span>`;
  $("check").closest(".bar").after(bar);
  const style = document.createElement("style");
  style.textContent = `
    #assistBar label { display: flex; align-items: center; gap: 5px; min-height: 32px; cursor: pointer; }
    #assistBar input { margin: 0; width: 16px; height: 16px; accent-color: var(--accent); }
    #assistBar button:disabled { opacity: .55; cursor: default; }
    #assistBar button { font-variant-numeric: tabular-nums; }
    @media (max-width: 450px) {
      #assistBar, #assistBar .bar { gap: 6px; }
      #assistBar label { gap: 4px; }
      #assistBar button { font-size: .82rem; padding: 6px; }
    }`;
  document.head.append(style);

  const assist = $("assist"), candidates = $("candidates");
  const apply = $("assistApply"), next = $("assistNext"), status = $("status");
  const warning = "全マス通過・唯一解の前提に合わない線があります";
  const blocked = new Set(), drawn = new Set();
  let puzzle, source, snapshot, result, trial, hint, notice = "";

  function message(text, bad = false) {
    notice = text;
    status.textContent = text;
    status.className = bad ? "status bad" : "status";
  }
  function dismiss() {
    if (notice && status.textContent === notice) message("");
    notice = "";
    hint = null;
  }
  function refresh() {
    const p = P();
    // load は同じ問題でも Set を作り直す。消した線に依存する × は持ち越さない。
    const loaded = p !== puzzle || source !== edges;
    let reset = loaded;
    if (!reset) {
      for (const k of snapshot) if (!edges.has(k)) { reset = true; break; }
    }
    if (reset || edges.size !== snapshot.size) {
      if (reset) blocked.clear();
      if (loaded) {
        cv.parentElement.scrollLeft = 0;
        if (!showAnswer) $("reveal").textContent = "解答を見る";
      }
      hint = null;
      message("");
      puzzle = p;
      source = edges;
      snapshot = new Set(edges);
      drawn.clear();
      for (const k of edges) {
        const [a, b] = k.split("-").map(Number);
        drawn.add(a); drawn.add(b);
      }
      result = null;
    }
    if (!result) {
      result = NumlinAssist.deduce(p, edges, blocked);
      trial = null;
    }
  }
  const problem = () => result.contradiction || trial?.contradiction;

  function overlay() {
    refresh();
    const disabled = !!result.disabled;
    $("assistNote").hidden = !disabled;
    assist.disabled = candidates.disabled = disabled;
    const count = problem() ? 0 : result.lines.size;
    apply.textContent = "決まる線を引く（" + count + "本）";
    apply.disabled = disabled || showAnswer || !count;
    next.disabled = disabled || showAnswer;
    next.title = hint ? "表示中の一手を確定して次へ" : "決まる辺と理由を表示";
    if (disabled || showAnswer) { dismiss(); return; }
    const bad = problem();
    if (bad && !assist.checked && notice !== warning) return;
    if (!bad && !assist.checked && !candidates.checked && !hint) return;

    const { w, clues } = puzzle;
    const x = c => (c % w + .5) * cell, y = c => (Math.floor(c / w) + .5) * cell;
    const accent = css("--accent"), ink = css("--ink");
    const segment = (a, b, from, to) => {
      const dx = x(b) - x(a), dy = y(b) - y(a);
      g.moveTo(x(a) + dx * from, y(a) + dy * from);
      g.lineTo(x(a) + dx * to, y(a) + dy * to);
    };
    const line = (a, b) => {
      const inset = Math.min(.495, .43 + g.lineWidth / (2 * cell));
      segment(a, b, clues[a] ? inset : 0, clues[b] ? 1 - inset : 1);
    };
    const cross = (a, b, r) => {
      const cx = (x(a) + x(b)) / 2, cy = (y(a) + y(b)) / 2;
      g.moveTo(cx - r, cy - r); g.lineTo(cx + r, cy + r);
      g.moveTo(cx - r, cy + r); g.lineTo(cx + r, cy - r);
    };
    g.save();
    if (bad) {
      message(warning, true);
      g.strokeStyle = g.fillStyle = css("--bad");
      g.lineWidth = Math.max(2, cell * .08);
      const r = cell * .44;
      for (const c of new Set(bad.cells)) {
        g.globalAlpha = .12;
        g.fillRect(x(c) - r, y(c) - r, 2 * r, 2 * r);
        g.globalAlpha = 1;
        g.strokeRect(x(c) - r, y(c) - r, 2 * r, 2 * r);
      }
      g.restore();
      return;
    }
    if (assist.checked) {
      g.strokeStyle = accent; g.globalAlpha = .64;
      g.lineCap = "round"; g.lineWidth = Math.max(2.5, cell * .17);
      g.beginPath();
      for (const m of result.steps) if (m.line) line(m.a, m.b);
      g.stroke();
      g.strokeStyle = css("--muted"); g.globalAlpha = .64;
      g.lineCap = "round"; g.lineWidth = Math.max(1, cell * .04);
      g.beginPath();
      const r = Math.max(1.8, cell * .076);
      for (const m of result.steps) if (!m.line) cross(m.a, m.b, r);
      for (const k of blocked) {
        if (result.crosses.has(k)) continue;
        const [a, b] = k.split("-").map(Number);
        cross(a, b, r);
      }
      g.stroke();
    }
    if (candidates.checked) {
      g.strokeStyle = ink; g.globalAlpha = .84;
      g.lineCap = "round"; g.lineWidth = Math.max(1.4, cell * .062);
      g.setLineDash([cell * .025, cell * .115]);
      g.beginPath();
      for (const [a, b] of result.candidates) {
        if (hint && key(a, b) === hint.edge) continue;
        if (!assist.checked && !clues[a] && !drawn.has(a)) continue;
        if (clues[a]) segment(a, b, .47, .80);
        else segment(a, b, .18, .50);
      }
      g.stroke();
      g.setLineDash([]);
    }
    if (hint) {
      const { a, b } = hint;
      g.globalAlpha = 1;
      g.strokeStyle = accent; g.lineCap = "round";
      g.lineWidth = hint.line ? cell * .25 : Math.max(2, cell * .09);
      g.beginPath();
      if (hint.line) line(a, b);
      else cross(a, b, cell * .14);
      g.stroke();
      g.strokeStyle = ink; g.lineWidth = Math.max(1.5, cell * .055);
      g.beginPath();
      const shift = (Number(!!clues[a]) - Number(!!clues[b])) * .19;
      const radius = clues[a] && clues[b] ? .18 : shift ? .26 : .31;
      g.arc((x(a) + x(b)) / 2 + shift * (x(b) - x(a)),
        (y(a) + y(b)) / 2 + shift * (y(b) - y(a)), cell * radius, 0, 2 * Math.PI);
      g.stroke();
    }
    g.restore();
  }

  function addLines(keys) {
    for (const k of keys) {
      if (edges.has(k)) continue;
      edges.add(k);
      history.push(k);
    }
    save();
  }
  // 盤が横に収まらない端末でも、ボタンで指定された辺を見える位置に出す。
  // なぞっている間はスクロールさせない。
  function showCells(a, b = a) {
    const pane = cv.parentElement;
    if (a == null || pane.scrollWidth <= pane.clientWidth) return;
    const bounds = pane.getBoundingClientRect();
    const mid = cv.getBoundingClientRect().left + (a % puzzle.w + b % puzzle.w + 1) * cell / 2;
    if (mid - cell < bounds.left || mid + cell > bounds.right)
      pane.scrollLeft += mid - (bounds.left + bounds.right) / 2;
  }
  apply.onclick = () => {
    // 一括確定で既知になった × を「次の一手」で何十回もたどらずに済むようにする。
    for (const k of result.crosses) blocked.add(k);
    addLines(result.lines);
    draw();
  };
  next.onclick = () => {
    if (hint) {
      if (hint.line) addLines([hint.edge]);
      else {
        blocked.add(hint.edge);
        if (hint.rule === "trial") result = null;
      }
      dismiss();
      refresh();
    }
    if (!problem()) {
      hint = result.steps.find(m => m.line) || result.steps.find(m => !blocked.has(m.edge));
      if (!hint) {
        trial ??= NumlinAssist.assume(result);
        hint = trial.step;
      }
    }
    if (problem()) message(warning, true);
    else message(hint ? hint.reason : "いまの手筋では決まりません");
    draw();
    if (hint) showCells(hint.a, hint.b);
    else if (problem()) showCells(problem().cells[0]);
  };
  for (const input of [assist, candidates]) {
    const name = "numlin:" + input.id;
    input.checked = store.get(name) === true;
    input.onchange = () => {
      store.set(name, input.checked);
      if (input === assist && !input.checked && notice === warning) dismiss();
      draw();
    };
  }
  // 元の pointermove は draw の直後に status を空にする。
  cv.addEventListener("pointermove", () => {
    if (status.textContent || showAnswer) return;
    if (assist.checked && problem()) message(warning, true);
    else if (hint) message(hint.reason);
  });
  $("clear").addEventListener("click", () => {
    // 線が空でも、確認済みの × や一手のプレビューが残っていることがある。
    if (blocked.size) { blocked.clear(); result = null; }
    if (!result || hint || trial) { dismiss(); draw(); }
  });
  $("check").addEventListener("click", () => {
    if (hint || (assist.checked && problem())) { dismiss(); draw(); }
  });
  const base = draw;
  draw = function () { base(); overlay(); };
  // 登録済みのテーマ変更リスナーは元の draw を保持している。
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => requestAnimationFrame(draw));
  draw();
})();

// カタログからのリンク（ページ名#問題の id）で、その問題を開く。
if (typeof document !== "undefined" && typeof DATA !== "undefined" && typeof load === "function") (() => {
  const open = () => {
    let id;
    try { id = decodeURIComponent(location.hash.slice(1)); } catch (e) { return; }
    if (!id) return;
    const i = DATA.puzzles.findIndex(p => String(p.id) === id);
    if (i >= 0 && i !== cur) load(i);
  };
  addEventListener("hashchange", open);
  open();
})();
