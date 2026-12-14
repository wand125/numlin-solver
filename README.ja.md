# numlin-solver

ナンバーリンクを解く Rust ライブラリとコマンドラインツールです。解なし・唯一解・複数解を判定し、最初に見つけた解を線の図で表示できます。[English](README.md)

同じ数字を縦横に隣り合うマスを通る1本の線で結びます。線は交差も分岐もせず、同じマスを2回通ることもできません。使わないマスがあっても構いません。エンジンは局所的な回り道を短くした形の解（正規解）を探します。正規解が1つなら、同じ線の2点を未使用の辺でつなぎ直せるかを調べます。途中のマスがすべて空いていれば元の線の一部を置き換えられるので、複数解と判定します。

## リポジトリの構成

以下で説明するソルバーは、リポジトリ直下のクレートです。ほかのディレクトリには周辺の道具があり、それぞれに README があります。

| ディレクトリ | 内容 |
|---|---|
| `src/`、`tests/`、`bench/` | ソルバーのライブラリと CLI、その試験、種から作ったベンチマーク用の盤面 |
| [`generator/`](generator/) | 問題の生成器。整数の種から参照問題を作って山登りで難しくする系統と、semiexp さんの puzrs の生成器に手を入れて点対称の問題を作り、唯一解で単調でないものを選ぶ系統があります。20×20 以上の盤では、唯一性の厳密判定を SAT に任せ、その前に、既知の解のそばの別解を安く探す検査をかけられます。 |
| [`web/`](web/) | 2 つのエンジンを WebAssembly にして Web Worker で動かす、静的なブラウザ版 |
| [`research/native/`](research/native/) | ナンバーリンクの規則を直接実装した実験用の CDCL ソルバー。開発は終了していて、README に分かったことを残しています。 |
| [`research/assist/`](research/assist/) | 人の手筋を規則にした補助（決まる線、一手仮定）と、盤がどの深さの読みを要求するかを測る道具 |
| [`research/frontier/`](research/frontier/) | 回り道や空きマスを含むすべての解を数える実験用のプログラム |

`research/` のクレートは独立していて、直下のクレートと一緒にはビルドされません。このリポジトリにある盤面は、すべてこれらの道具で生成したものか、試験のために手で書いたものです。ほかの人が発表した問題は含みません。[PUZZLES.md](PUZZLES.md) · 元にしたコードの一覧は [THIRD_PARTY.md](THIRD_PARTY.md)

## ビルド

安定版の Rust、Git、SAT バックエンドのビルドに使う C++ コンパイラが必要です。リポジトリのルートでビルドできます。2行目を実行すると CLI がインストールされます。

```sh
cargo build --release --locked
cargo install --path . --locked
```

## CLI

```sh
numlin-solver solve bench/smoke.txt --engine auto --threads 2 --answer
numlin-solver solve 'https://puzz.link/p?numlin/4/2/1h12h2' --engine sat --threads 2 --timeout 5 --json
numlin-solver convert bench/smoke.txt --to url
numlin-solver convert 'p?numlin/4/2/1h12h2' --to text
```

最初の例は複数解です。3の線の右端の1辺は、その下の空きマス2つを通る線に置き換えられます。

| コマンド・オプション | 動作 |
| --- | --- |
| `solve FILE\|URL` | 解数の区分、唯一解かどうか、採用したエンジン、その求解時間を秒で表示します。 |
| `--engine auto\|dfs\|sat\|flow` | エンジンを選びます。既定は `auto` です。 |
| `--threads N` | 探索に使うスレッド数を1～256で指定します。既定は利用可能な並列数で、上限は256です。 |
| `--answer` | 最初の解を線で描きます。JSON では線のビットマスクと回り道の経路を出力します。 |
| `--json` | 標準出力に JSON オブジェクトを1件書きます。 |
| `--timeout SECS` | ワーカーの起動を含む制限時間を秒で指定します。小数も使えます。0なら即時に期限切れになります。既定は無制限です。 |
| `convert FILE\|URL --to url\|text` | puzz.link の URL または上下をハイフンで囲んだテキストを出力します。テキストでは英字のラベルも維持します。 |
| `-h`、`--help`、`-V`、`--version` | ヘルプまたはバージョンを表示します。各サブコマンドにも `--help` があります。 |

JSON の `solutions` は 0・1・2 のいずれかで、**2は2解以上**を表します。`unique` は回り道も調べたあとの判定です。`canonical_solutions` はその前に採用エンジンが数えた正規解の数です。DFS は3以上も返し、SAT は2で打ち切ります。`engine` は `dfs` または `sat`、`elapsed_seconds` は採用したワーカーが探索と回り道の判定に要した秒数です。`--answer` を付けると、行順の線データ `first_solution` と、回り道の両端を含むマス番号の列 `detour` が加わります。該当する解や経路がなければ `null` です。

解なしを含む正常終了の終了コードは0です。入力やワーカーのエラーは2、時間切れは124、Ctrl-C による中止は130です。中止時は実行中のワーカーを終了させ、終了状態を回収します。

### 入力形式

両コマンドとも UTF-8 のファイルまたは puzz.link の URL を受け付けます。URL は手元で復号します。幅と高さは各1～64マス、数字の組は1～254組です。それぞれの数字には端点が2つ必要です。

- **ニコリ形式テキスト**では盤面の1行をテキストの1行に書き、空きマスを `.` で表します。1～9はそのまま、10～99は `,10` のように、100～4095は `,{100}` のように書けます。ドットがない入力は全マスを数字で埋めた解答図として読み、同じ数字が連なる線の端点を取り出します。
- **枠つきテキスト**では上下に盤面の幅と同じ数のハイフンを置きます。各マスにはドット、整数、または半角英字1文字を書けます。複数桁の数字を使う行では、マスを空白で区切ります。
- **puzz.link** は `https://puzz.link/p?numlin/…` と `p?numlin/…` の両方を読めます。数字のラベルは変換後も維持します。英字を含む盤面を URL にすると、すべての組に出現順で番号を振ります。

### エンジンの選び方

`auto` は SAT と DFS を別々の子プロセスで動かします。どちらも単独で盤面全体の答えを出せます。先に検証を通った結果を採用し、もう一方を終了させて回収します。一方が失敗しても、残った方の探索は続きます。1スレッドでは盤面全体の SAT だけを実行し、2スレッドでは各エンジンに1スレッドずつ割り当てます。

225マス未満の盤面では、SAT に1スレッドを割り当ててフロー制約を外し、残りを DFS に回します。それ以上の盤面では、フロー制約つきの協調 SAT を使います。2スレッド以上あるときは、先に DFS を4方向に最大1万ステップずつ試して進み具合を見積もります。最もよい進み具合が 1e-7 以上 1e-5 未満のときは、同じ試走を各10万ステップまで延ばします。この見積もりはスレッドの配分にだけ使います。

| 試走で最もよかった進み具合 | N スレッド中の SAT | N = 8 での SAT / DFS |
|---|---:|---:|
| 最初の試走で 1e-7 未満、または延長しても 1e-5 未満 | N − 1 | 7 / 1 |
| 1e-4 以上、または試走中に完走 | max(1, floor(N / 4)) | 2 / 6 |
| それ以外 | floor(N / 2) | 4 / 4 |

`auto` の DFS は正規解を2つ見つけた時点で止まります。4方向を各10万ステップ競わせ、最も進んだ状態から処理を分け合いながら続けます。進みが最も遅い区分では8方向すべてを競わせます。`Options::race_budget` を既定値から変えると、試走を省いて半々に配分し、その値を4方向の予算に使います。`auto` の DFS も `dfs` も、指紋だけで照合する失敗メモを使いません。

- `dfs` は DFS の正規解をすべて数えます。8方向を競わせ、向きごとの既定予算は1,000万ステップです。
- `sat` は盤面を行の走査順で部分問題（キューブ）に分け、正規解を2つ見つけた時点で止まります。
- `flow` は盤面の大きさによらず全スレッドを協調 SAT に割り当てます。採用エンジンは `sat` と表示されます。

協調 SAT では、全スレッドが同じフロー制約つきのモデルを使います。1スレッドなら盤面全体を探索します。複数スレッドでは、フローのしきい値で探索を分け、スレッドあたり最大8個のキューブを用意して、短い学習節を交換します。手の空いたスレッドがあると、累計262,144回の衝突に達したスレッドは、長引いているキューブか最後のキューブを2つに分けられます。分けたキューブは、16,384回の衝突を重ねるまで再び分けられません。複数解の盤面では、最初に返る解が実行のたびに変わることがあります。

[rowscan_dfs の README](https://github.com/wand125/rowscan_dfs/blob/ffceba7643fe9fd3d89ca5d6f5cf31d37b004a47/README.md) · [cspuz_core の NUMLIN-FORK.md](https://github.com/wand125/cspuz_core/blob/f4914b42b08871b5d0d04fa0d23095a45e2dc6fe/NUMLIN-FORK.md)

## Rust ライブラリ

利用するクレートの `Cargo.toml` に依存を追加します。

```toml
[dependencies]
numlin_solver = { git = "https://github.com/wand125/numlin-solver" }
```

```rust
use numlin_solver::{solve, Board, Options, Selection};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let board = Board::parse("1..1\n2..2")?;
    let options = Options { engine: Selection::Dfs, threads: 1, ..Options::default() };
    let solution = solve(&board, &options)?;
    assert!(solution.is_unique());
    if let Some(links) = &solution.first_solution {
        println!("{}", board.answer_text(links)?);
    }
    Ok(())
}
```

`Solution::solutions` は回り道を考慮したあとの解数です。CLI と同じ3区分にするには `solution.solutions.min(2)` を使います。`links[y * width + x]` の各ビットは上1・右2・下4・左8で、0は未使用マスです。`board.pair_ids(links)` は線のつながりを検査し、マスごとに所属する組の番号を返します。組の番号は最初の出現順で、1から始まります。

時間制限のない `Selection::Dfs` と `Selection::Sat` は呼び出し元のプロセスで動作します。`Selection::Auto`、`Selection::Flow`、時間制限つきの実行、`solve_cancellable` は子プロセスとして CLI を使います。既定では呼び出し元の実行ファイルと同じディレクトリ、次に `PATH` から `numlin-solver` を探します。`Options::worker_executable` で実行ファイルを指定することもできます。

```rust
use numlin_solver::{solve_cancellable, Board, Error, Options, Solution};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn run(board: &Board, stop: &AtomicBool) -> Result<Solution, Error> {
    let options = Options { threads: 2, timeout: Some(Duration::from_secs(5)), ..Options::default() };
    solve_cancellable(board, &options, stop)
}
// 中止する側のスレッドで stop.store(true, Ordering::Relaxed) を呼びます。
```

中止すると `Error::Cancelled`、時間切れなら `Error::TimedOut` が返ります。どちらも子プロセスを回収してから戻ります。低水準の API `solve_request` は1つのエンジンを直接実行します。CLI の内部用引数 `--worker` は標準入力から改行で終わる JSON の `Request` を1件読み、標準出力に返答を1件書きます。

## 試験とベンチ

```sh
cargo test --release
cargo clippy --release --all-targets -- -D warnings
python3 bench/run.py bench/smoke.txt --threads 2
```

試験では種を固定した4×4～6×6盤で、ルールを満たすすべての経路の組み合わせを列挙して照合します。`NUMLIN_REFERENCE_WORKER` に互換ワーカーの実行ファイルを指定すると、両エンジンの最初の解と回り道も比較します。ベンチでは10×10～30×30の自作盤を生成し、全エンジンと指定スレッド数で解数の区分が一致することを確かめ、結果を TSV と Markdown に書き出します。[ベンチの作り方と実行方法](bench/README.md)

## ライセンスと元のコード

本クレートは MIT ライセンスです。求解処理、ワーカー間の通信、盤面の変換処理は `numlin_desktop` から移植しました。DFS には `rowscan_dfs`、SAT には `cspuz_core` のナンバーリンク用フォークを使っています。[本クレートのライセンス](LICENSE) · [バックエンドのライセンス](https://github.com/wand125/cspuz_core/blob/1ce42c5d53bc5d604e09abb7b34aa3596b4bd13d/LICENSE)

`src/detour.rs` の回り道の判定は `cspuz_solver_backend` の `find_another_answer` を移植したものです。元のコードは MIT ライセンスで、著作権表示は Copyright (c) 2021- semiexp です。[元の関数](https://github.com/wand125/cspuz_core/blob/1ce42c5d53bc5d604e09abb7b34aa3596b4bd13d/cspuz_solver_backend/src/puzzle/numlin.rs#L133) · [MIT ライセンス表記](LICENSE)
