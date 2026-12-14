import {decodePuzzle, answerText, answerSVG} from './answer.js';
import {defaults, Scheduler} from './scheduler.js';
import {DFSScheduler} from './dfs_scheduler.js';
import {CoopScheduler} from './coop_scheduler.js';
import {PortfolioScheduler, DFS_OPTIONS} from './portfolio.js';
export const I18N = {
  "lang_ja": {"en":"日本語", "ja":"日本語"},
  "lang_en": {"en":"English", "ja":"English"},
  "answer_text": {"en":"Answer as text", "ja":"解答図のテキスト"},
  "memory_value": {"en":"{n} MiB", "ja":"{n} MiB"},
  "title": {"en": "Numberlink solver", "ja": "ナンバーリンク ソルバー"},
  "theme": {"en": "Theme", "ja": "テーマ"},
  "auto": {"en": "Auto", "ja": "自動"},
  "light": {"en": "Light", "ja": "ライト"},
  "dark": {"en": "Dark", "ja": "ダーク"},
  "language": {"en": "Language", "ja": "言語"},
  "url": {"en": "Puzzle URL", "ja": "問題URL"},
  "placeholder": {"en": "https://puzz.link/p?numlin/… or p?numlin/…", "ja": "https://puzz.link/p?numlin/… または p?numlin/…"},
  "workers": {"en": "Workers", "ja": "ワーカー数"},
  "engine": {"en": "Engine", "ja": "エンジン"},
  "portfolio": {"en": "Auto (cooperative SAT + DFS)", "ja": "自動（協調 SAT ＋ 行走査 DFS）"},
  "portfolio_old": {"en": "Plain SAT + cubes + DFS", "ja": "単体 SAT ＋ キューブ ＋ 行走査 DFS"},
  "coop": {"en": "Cooperative SAT", "ja": "協調 SAT"},
  "coop_winner": {"en": "Cooperative SAT", "ja": "協調 SAT"},
  "coop_stats": {"en": " · {c} conflicts · {n} shared clauses", "ja": " · 衝突 {c} 回 · 共有節 {n} 件"},
  "sat": {"en": "SAT cube-and-conquer", "ja": "SAT キューブ分割探索"},
  "dfs": {"en": "Row-scan DFS", "ja": "行走査DFS"},
  "start": {"en": "Solve puzzle", "ja": "問題を解く"},
  "stop": {"en": "Stop", "ja": "停止"},
  "samples": {"en": "Sample puzzles", "ja": "サンプル問題"},
  "ready": {"en": "Ready", "ja": "準備完了"},
  "done": {"en": "Cubes completed", "ja": "完了キューブ数"},
  "work": {"en": "Estimated work", "ja": "推定探索量"},
  "elapsed": {"en": "Elapsed", "ja": "経過時間"},
  "cpu": {"en": "Sum of cube times", "ja": "キューブ処理時間の合計"},
  "steals": {"en": "Steals", "ja": "仕事の分割数"},
  "worker": {"en": "Worker", "ja": "ワーカー"},
  "task_cube": {"en": "Task / cube", "ja": "処理／キューブ"},
  "depth": {"en": "Depth", "ja": "深さ"},
  "estimate": {"en": "Estimate", "ja": "推定量"},
  "running": {"en": "Running", "ja": "実行時間"},
  "memory": {"en": "Wasm memory", "ja": "Wasm メモリ"},
  "recent": {"en": "Recent completions", "ja": "最近の完了"},
  "cube": {"en": "Cube", "ja": "キューブ"},
  "answers": {"en": "Answers", "ja": "解の数"},
  "time": {"en": "Time", "ja": "時間"},
  "log": {"en": "Log", "ja": "ログ"},
  "download": {"en": "Download log", "ja": "ログを保存"},
  "solver_log": {"en": "Solver log", "ja": "ソルバーのログ"},
  "answer": {"en": "Answer", "ja": "解答図"},
  "copy": {"en": "Copy as text", "ja": "テキストとしてコピー"},
  "copied": {"en": "Copied", "ja": "コピーしました"},
  "copy_error": {"en": "Could not copy. Select and copy the text below.", "ja": "コピーできませんでした。下のテキストを選択してコピーしてください。"},
  "answer_caption": {"en": "First answer · {n} answers found{empty}", "ja": "最初の解 · {n} 解を発見{empty}"},
  "has_empty": {"en": " (has empty cells)", "ja": "（空きマスあり）"},
  "seconds": {"en": "{n} s", "ja": "{n} 秒"},
  "loading_dfs": {"en": "Loading solver…", "ja": "ソルバーを読み込み中…"},
  "generating": {"en": "Generating cubes…", "ja": "キューブを生成中…"},
  "racing": {"en": "Racing directions", "ja": "方向を比較中"},
  "continuing": {"en": "Searching direction {d}{estimate}{steps}", "ja": "方向 {d} を探索中{estimate}{steps}"},
  "dfs_estimate": {"en": " · estimated {n}%", "ja": " · 推定 {n}%"},
  "dfs_steps": {"en": " · {n} / {total} steps", "ja": " · {n} / {total} ステップ"},
  "solving_dfs": {"en": "Solving", "ja": "探索中"},
  "solving_sat": {"en": "Solving · {n} answers found", "ja": "探索中 · {n} 解を発見"},
  "complete": {"en": "Finished", "ja": "完了"},
  "stopped": {"en": "Stopped", "ja": "停止しました"},
  "error": {"en": "Solver error", "ja": "ソルバーエラー"},
  "task": {"en": "Task", "ja": "処理"},
  "steps": {"en": "Steps", "ja": "ステップ数"},
  "progress": {"en": "Progress", "ja": "進捗"},
  "est_total": {"en": "Est total", "ja": "推定総量"},
  "finished": {"en": "Finished", "ja": "完了"},
  "yes": {"en": "yes", "ja": "はい"},
  "no": {"en": "no", "ja": "いいえ"},
  "preparing": {"en": "preparing", "ja": "準備中"},
  "race_dir": {"en": "race dir {d}", "ja": "方向 {d} を比較中"},
  "continue_dir": {"en": "continue dir {d}", "ja": "方向 {d} を継続中"},
  "dir": {"en": "dir {d}", "ja": "方向 {d}"},
  "solve": {"en": "solve", "ja": "探索"},
  "split": {"en": "split", "ja": "分割"},
  "cubes_task": {"en": "cubes", "ja": "生成"},
  "idle": {"en": "idle", "ja": "待機中"},
  "loading": {"en": "loading", "ja": "読み込み中"},
  "incomplete": {"en": "Stopped; search is incomplete.", "ja": "停止しました。探索は未完了です。"},
  "dfs_result": {"en": "Solutions found: {n} · direction {d} · {time}", "ja": "発見した解: {n} · 方向 {d} · {time}"},
  "sat_result": {"en": "Solutions (up to {max}): {n} · {classification} · {time}", "ja": "解の数（上限 {max}）: {n} · {classification} · {time}"},
  "plain_winner": {"en":"Plain SAT finished first", "ja":"単体 SAT が先着"},
  "cubes_winner": {"en":"Cubes finished first", "ja":"cube が先着"},
  "short_exists": {"en": "short solution exists", "ja": "短い解あり"},
  "no_short": {"en": "no short solution", "ja": "短い解なし"},
  "not_unique": {"en": "not unique", "ja": "複数解"},
  "no_solution": {"en": "no solution", "ja": "解なし"},
  "unique": {"en": "unique in canonical search", "ja": "正規化した探索で一意"},
  "limit": {"en": "answer limit reached", "ja": "解の上限に到達"},
  "error_url": {"en": "Enter a puzz.link Numberlink URL (or p?numlin/… path).", "ja": "puzz.link のナンバーリンクURL（または p?numlin/…）を入力してください。"},
  "error_hints": {"en": "Invalid puzzle hints. Check dimensions, encoding and clue pairs.", "ja": "問題データが不正です。サイズ・符号・数字のペアを確認してください。"},
  "error_dimensions": {"en": "Board dimensions exceed this engine’s limits.", "ja": "盤面サイズがこのエンジンの上限を超えています。"},
  "error_pairs": {"en":"This engine supports at most 254 clue pairs.", "ja":"このエンジンの数字ペアは254組までです。"},
  "error_workers": {"en": "Workers must be 1..64.", "ja": "ワーカー数は1〜64で指定してください。"},
  "error_memo": {"en": "Memo bits must be 0..27.", "ja": "メモ化ビット数は0〜27で指定してください。"},
  "error_direction": {"en": "Choose race, recommended, all, or direction 0..7.", "ja": "レース・推奨・全方向・方向0〜7のいずれかを選んでください。"},
  "error_load": {"en": "Could not load the solver. Reload the page and try again.", "ja": "ソルバーを読み込めませんでした。ページを再読み込みしてください。"},
  "error_memory": {"en": "Insufficient memory. Reduce workers.", "ja": "メモリが不足しています。ワーカー数を減らしてください。"},
  "error_generic": {"en": "Solver failed. See the log for details.", "ja": "ソルバーが失敗しました。詳細はログを確認してください。"},
  "theme_aria": {"en": "Color theme", "ja": "配色テーマ"},
};
let language = document.documentElement.lang;
const t = (id, values = {}) => I18N[id][language].replace(/\{(\w+)\}/g, (_, key) => values[key] ?? "");
const $ = id => document.getElementById(id);
const form = $('solver-form');

function applyLanguage() {
  document.documentElement.lang = language;
  for (const node of document.querySelectorAll('[data-i18n]')) node.textContent = t(node.dataset.i18n);
  for (const node of document.querySelectorAll('[data-i18n-aria]')) node.setAttribute('aria-label', t(node.dataset.i18nAria));
  for (const node of document.querySelectorAll('[data-i18n-placeholder]')) node.placeholder = t(node.dataset.i18nPlaceholder);
  for (const input of document.querySelectorAll('[name=language]')) input.checked = input.value === language;
  if (scheduler) render(scheduler);
  else { $('elapsed').textContent = t('seconds', {n:'0.0'}); $('cpu').textContent = t('seconds', {n:'0.0'}); }
  delete document.documentElement.dataset.i18nPending;
}
function displayError(message) {
  if (/expected.*(numlin|width|height)/i.test(message)) return t('error_url');
  if (/254 pairs/.test(message)) return t('error_pairs');
  if (/dimensions|cell array/.test(message)) return t('error_dimensions');
  if (/hint|clue|board|encoding/.test(message)) return t('error_hints');
  if (/Workers/.test(message)) return t('error_workers');
  if (/Memo bits/.test(message)) return t('error_memo');
  if (/direction/i.test(message)) return t('error_direction');
  if (/alloc|memory/i.test(message)) return t('error_memory');
  if (/load|fetch|worker failed/i.test(message)) return t('error_load');
  return t('error_generic');
}
let displayedAnswer = null, displayedLanguage = null, copyState = '';
function clearAnswer() {
  displayedAnswer = null; copyState = '';
  $('answer-section').hidden = true; $('answer-diagram').replaceChildren();
  $('answer-caption').textContent = ''; $('copy-status').textContent = '';
  $('answer-text').value = ''; $('answer-text').hidden = true;
}
function renderAnswer(s) {
  const answer = s.result?.answer || s.answer;
  if (!answer) return;
  $('answer-section').hidden = false;
  if (displayedAnswer !== answer || displayedLanguage !== language) {
    const {clues} = decodePuzzle(s.url);
    $('answer-diagram').replaceChildren(answerSVG(answer, clues, t('answer')));
    $('answer-text').value = answerText(answer, clues);
    displayedAnswer = answer; displayedLanguage = language;
  }
  const n = s.result?.status === 'complete' ? s.result.answers : s.engine === 'dfs' ? s.answerSolutions ?? 0 : Math.min(s.found, s.o.max);
  $('answer-caption').textContent = t('answer_caption', {n, empty:answer.has_empty ? t('has_empty') : ''});
  $('copy-status').textContent = copyState ? t(copyState) : '';
}
$('copy-answer').addEventListener('click', async () => {
  const text = $('answer-text').value;
  try {
    if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(text);
    else {
      const area = $('answer-text'); area.hidden = false; area.select();
      if (!document.execCommand('copy')) throw Error('copy');
      area.hidden = true;
    }
    copyState = 'copied';
  } catch {
    copyState = 'copy_error'; $('answer-text').hidden = false; $('answer-text').select();
  }
  $('copy-status').textContent = t(copyState);
});
for (const input of document.querySelectorAll('[name=language]')) input.addEventListener('change', () => {
  language = input.value;
  try { localStorage.setItem('numlin-lang', language); } catch {}
  applyLanguage();
});
$('theme').value = document.documentElement.dataset.theme || 'auto';
$('theme').addEventListener('change', () => {
  const theme = $('theme').value;
  if (theme === 'auto') delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
  try { localStorage.setItem('numlin-theme', theme); } catch {}
});
const params = new URLSearchParams(location.search);
const threads = params.get('threads') ?? params.get('workers');
form.elements.threads.value = threads || defaults.threads;
const engines = new Map([['sat', Scheduler], ['dfs', DFSScheduler], ['coop', CoopScheduler],
  ['portfolio', PortfolioScheduler], ['portfolio-old', PortfolioScheduler]]);
form.elements.engine.value = engines.has(params.get('engine')) ? params.get('engine') : 'portfolio';
function updateEngine() {
  document.documentElement.dataset.engine = form.elements.engine.value;
}
form.addEventListener('change', e => { if (e.target.name === 'engine') updateEngine(); });
updateEngine();
$('url').value = params.get('url') || '';
let scheduler;
applyLanguage();
const log = $('log');
const seconds = ms => t('seconds', {n:(ms/1000).toFixed(1)});
function cells(row, values) { for (const value of values) { const td = document.createElement('td'); td.textContent = value; row.append(td); } }
function render(run) {
  const s = run.current ?? run;
  const active = run.active();
  const coop = s.engine === 'coop';
  const dfs = s.engine === 'dfs';
  $('start').disabled = active; $('stop').disabled = !active; $('download').disabled = !run.logs.length;
  for (const element of form.querySelectorAll('input,select')) element.disabled = active;
  if (!active) updateEngine();
  const report = s.continuation?.report;
  const dfsStatus = s.isRace ? s.raceStage === 'race' ? t('racing') : t('continuing', {
    d:s.continuation?.direction,
    estimate:report ? t('dfs_estimate', {n:(100*report.progress).toFixed(1)}) : '',
    steps:report ? t('dfs_steps', {n:report.steps.toExponential(1), total:report.est_total === null ? '∞' : report.est_total.toExponential(1)}) : '',
  }) : t('solving_dfs');
  $('status').textContent = ({generating: dfs ? t('loading_dfs') : t('generating'), solving: dfs ? dfsStatus : t('solving_sat', {n:Math.min(s.found,s.o.max)}), complete: t('complete'), stopped: t('stopped'), error: t('error')})[run.phase];
  if (coop) $('status').textContent += t('coop_stats', {c:s.conflicts, n:s.shared});
  $('done').textContent = `${s.done} / ${dfs ? s.startedDirections : s.total ?? s.nodes.filter(n => !n.synthetic).length}`;
  const liveTotal = s.liveTotal ? s.liveTotal() : s.totalEst;
  const work = liveTotal > 0 ? 100*s.workDone()/liveTotal : null;
  $('work').textContent = work === null ? '—' : `${work.toFixed(1)}%`;
  $('elapsed').textContent = seconds(run.result?.wall_ms ?? run.elapsed());
  const solveTask = dfs ? s.raceStage === 'continuation' ? 'resume' : 'dfs' : 'solve';
  const busy = s.slots.filter(slot => slot.job?.type === solveTask).reduce((ms,slot) => ms+s.now()-slot.job.started, 0);
  $('cpu').textContent = seconds(s.cpu+busy); $('steals').textContent = dfs ? '—' : s.steals;
  const raceTable = dfs && s.isRace;
  const headings = raceTable ? ['worker', 'task', 'steps', 'progress', 'est_total', 'finished', 'running', 'memory']
    : ['worker', 'task_cube', 'depth', 'estimate', 'running', 'memory'];
  const header = $('workers').closest('table').tHead.rows[0]; header.replaceChildren();
  for (const title of headings) {
    const th = document.createElement('th'); th.textContent = t(title);
    if (raceTable) th.style.display = 'table-cell';
    header.append(th);
  }
  $('workers').replaceChildren();
  if (raceTable) {
    const addRow = (slot, task, report, elapsed) => {
      const row = document.createElement('tr');
      cells(row, [slot.id, task, report?.steps ?? '—', report ? `${(100*report.progress).toFixed(3)}%` : '—',
        report ? report.est_total === null ? '∞' : report.est_total.toExponential(3) : '—',
        report ? report.finished ? t('yes') : t('no') : '—', elapsed === undefined ? '—' : seconds(elapsed),
        slot.peak ? t('memory_value', {n:(slot.peak/1048576).toFixed(0)}) : '—']);
      for (const td of row.cells) td.style.display = 'table-cell';
      $('workers').append(row);
    };
    for (const slot of s.slots) {
      const task = slot.raceDirection === undefined ? t('preparing') : t('race_dir', {d:slot.raceDirection});
      addRow(slot, task, slot.raceReport, slot.raceReport?.elapsed_ms ?? (slot.job ? s.now()-slot.job.started : undefined));
    }
    if (s.continuation) {
      const c = s.continuation;
      addRow(s.slots[c.worker], t('continue_dir', {d:c.direction}), c.report, c.elapsed_ms ?? s.now()-c.started);
    }
  } else {
    for (const slot of [...s.slots, ...(s.plainSlot ? [s.plainSlot] : [])]) {
      const n = !dfs && slot.job?.id !== undefined ? coop ? slot.job : s.nodes[slot.job.id] : null;
      const task = slot.job ? dfs ? slot.job.type === 'dfs' ? t('dir', {d:slot.job.direction}) : t('preparing')
        : `${t(slot.job.type === 'cubes' ? 'cubes_task' : slot.job.type)}${n ? ` / ${n.id}` : ''}` : active ? slot.ready ? t('idle') : t('loading') : t('stopped');
      const row = document.createElement('tr');
      cells(row, [slot.id, task,
        n?.depth ?? '—', n?.cube ? n.cube.est.toExponential(2) : '—', slot.job ? seconds(s.now()-slot.job.started) : '—', slot.peak ? t('memory_value', {n:(slot.peak/1048576).toFixed(0)}) : '—']);
      $('workers').append(row);
    }
  }
  $('recent').replaceChildren();
  for (const item of s.recent) { const row = document.createElement('tr'); cells(row, [String(item.id).startsWith('dir ') ? t('dir', {d:String(item.id).slice(4)}) : item.id, item.answers, seconds(item.elapsed_ms)]); $('recent').append(row); }
  renderAnswer(s);
  if (run.result) {
    window.numlinResult = run.result;
    $('result-json').textContent = JSON.stringify(run.result);
    document.documentElement.dataset.status = run.phase;
    if (run.phase === 'complete') {
      if (dfs) $('result').textContent = t('dfs_result', {n:run.result.solutions, d:run.result.direction, time:seconds(run.result.wall_ms)});
      else {
        const classification = s.o.short_only ? (run.result.answers ? t('short_exists') : t('no_short')) : run.result.answers >= 2 ? t('not_unique') : run.result.answers === 0 ? t('no_solution') : s.o.max > 1 ? t('unique') : t('limit');
        $('result').textContent = t('sat_result', {max:s.o.max, n:run.result.answers, classification, time:seconds(run.result.wall_ms)}) + ` · ${t(coop ? 'coop_winner' : run.result.winner === 'plain' ? 'plain_winner' : 'cubes_winner')}`;
      }
    } else $('result').textContent = run.phase === 'error' ? displayError(run.result.error) : t('incomplete');
    // Automation watches this event or #result-json. exit=1 does not close a user's tab.
    if (!run.reported) { run.reported = true; window.dispatchEvent(new CustomEvent('numlin-finished', {detail:run.result})); }
  }
}
form.addEventListener('submit', event => {
  event.preventDefault();
  if (!form.reportValidity()) return;
  clearAnswer();
  log.value = ''; $('result').textContent = ''; $('result-json').textContent = 'null'; window.numlinResult = null;
  document.documentElement.dataset.status = 'running';
  const engine = form.elements.engine.value;
  const options = {threads: Number(form.elements.threads.value), ...(engine === 'dfs' ? DFS_OPTIONS : {})};
  if (engine === 'portfolio-old') options.sat = 'sat';
  scheduler = new (engines.get(engine))({url: $('url').value.trim(), options, name: params.get('name') || 'numlin',
    workerFactory: (_, kind = engine) => new Worker(new URL(kind === 'dfs' ? './dfs_worker.js' : './worker.js', import.meta.url), {type: 'module'}), onChange: render,
    onLog: line => { const atBottom = log.scrollTop+log.clientHeight >= log.scrollHeight-30; log.value += line+'\n'; if (atBottom) log.scrollTop = log.scrollHeight; },
  });
  try { decodePuzzle(scheduler.url); scheduler.start(); } catch (e) { if (scheduler.phase === 'idle') { scheduler.started = scheduler.now(); scheduler.phase = 'generating'; } scheduler.finish('error', e.message); }
});
$('stop').addEventListener('click', () => scheduler?.stop());
$('download').addEventListener('click', () => {
  const url = URL.createObjectURL(new Blob([log.value], {type:'text/plain;charset=utf-8'}));
  const a = document.createElement('a'); a.href = url; a.download = `numlin-${new Date().toISOString().replaceAll(':','-')}.log`; a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
});
setInterval(() => scheduler?.tick(), 250);
window.addEventListener('pagehide', () => scheduler?.stop());
window.numlin = {start: () => form.requestSubmit(), stop: () => scheduler?.stop(), get scheduler() { return scheduler; }};
if (params.get('autostart') === '1' && $('url').value) form.requestSubmit();

// Sample puzzle links: fill the URL field (and nothing else) so the user can choose workers and engine before solving.
for (const a of document.querySelectorAll('#samples a.sample')) {
  a.addEventListener('click', (ev) => {
    ev.preventDefault();
    const input = document.getElementById('url');
    if (input.disabled) return;
    input.value = a.dataset.url;
    input.dispatchEvent(new Event('input', {bubbles: true}));
    input.focus();
  });
}
