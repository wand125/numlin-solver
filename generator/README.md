# ナンバーリンクの問題を作る

*This document is in Japanese. An English outline is in the [repository README](../README.md#generator).*

このディレクトリには問題を作る道具が 2 系統あります。

- **種から経路を作る系統**（この文書）: Python だけで経路を作り、山登りで難しくします。ソルバーの試験やベンチマークに使う参照問題を、種から再現できる形で作るためのものです。
- **点対称の問題を作る系統**（[puzrs/README.md](puzrs/README.md)）: semiexp さんの puzrs の生成器に手を入れたものを使い、数字の配置が点対称で、人が解いて面白い形の問題を作ります。

どちらの系統で作った問題も、第三者の問題を材料にしていません。[PUZZLES.md](../PUZZLES.md)

## 種から参照問題を作る

整数の種から経路を作り、両端だけを手がかりにします。公開版の `rowscan_dfs` で候補を検証し、8つの役割に合う問題を枠つきテキストで書き出す道具です。生成した問題は自作の問題として、このリポジトリの MIT ライセンスで公開します。試運転で選んだ15×15はそのままソルバーに渡せます。[o15c.txt](samples/o15c.txt)

## 準備

Python 3.9 以降の標準ライブラリと Rust のビルド環境を使います。このリポジトリの隣に公開版のソルバーを取得し、以下のコマンドを `generator/` で実行します。[wand125/rowscan_dfs](https://github.com/wand125/rowscan_dfs)

```sh
export CARGO_BUILD_JOBS=2
export RAYON_NUM_THREADS=2
git clone https://github.com/wand125/rowscan_dfs ../../rowscan_dfs
git -C ../../rowscan_dfs checkout a75970948164bc0982c03b0c85587b8bbfc8189d
nice -n 10 cargo build --locked --release --manifest-path ../../rowscan_dfs/Cargo.toml
export ROWSCAN_DFS="$PWD/../../rowscan_dfs/target/release/rowscan_dfs"
```

`check.py` と `harden.py` の既定は1ジョブで、各ソルバーを常に `--threads 1` で起動します。`--jobs` は同時に評価する候補の数です。ビルドと探索は順に実行してください。

## 小さい盤面で試す

```sh
nice -n 10 python3 gen.py --method sparse --width 7 --height 7 --seed 3 --out work/pool7
nice -n 10 python3 check.py work/pool7
nice -n 10 python3 harden.py work/pool7/sparse-7x7-3.json --seed 73 \
  --seconds 10 --iterations 32 --jobs 2 --out work/climb7
nice -n 10 python3 select.py work/climb7 --roles smoke --out work/selected7
nice -n 10 python3 check.py work/selected7/smoke.txt
nice -n 10 python3 -m unittest -v
```

`smoke` は各辺6〜8マスの唯一解を選ぶ試験用の役割です。本番の8役は既定で選択されます。

## 候補を作る

| `--method` | 経路の作り方 |
|---|---|
| `full`（全面型） | 蛇行するハミルトン路の端を隣のマスにつなぎ、閉路の辺を1本外す backbite を繰り返します。残りも分割できる切れ目を選び、最後の区間を含めて各路を12〜40マスにします。同じ路の離れた2点が隣接しない分割を優先します。 |
| `sparse`（余白型） | 角を1マス空けておき、空き領域の縁から乱数で1本ずつ路を伸ばします。既に置いた路と重ならず、自分自身にも戻らないので、保存した路はそのまま解の一例になります。 |

`--count N` は開始種から連続する N 個の種を使い、盤面ごとに JSON を1ファイル作ります。両方式とも複数解が出ることがあります。例えば次のコマンドで15×15の余白型を作り、唯一解だけを別のディレクトリに集められます。

```sh
nice -n 10 python3 gen.py --method sparse --width 15 --height 15 --seed 13 --count 4 --out work/pool15
nice -n 10 python3 check.py work/pool15 --jobs 2 --unique-out work/unique15
```

## 解数・時間・手数の読み方

`check.py` は候補 JSON または枠つきテキストを受け取り、盤面ごとに1行の JSON を出力します。ディレクトリを渡すと直下の候補 JSON が対象になります。

| フィールド | 意味 |
|---|---|
| `canonical_solutions` | 公開 CLI が最後まで列挙した近道の正規形の解数 |
| `unique`, `detour` | 通常のナンバーリンクとしての唯一性。正規解が1個なら、その解から別経路を作れるかを検査。見つかったときは両端を含むマス番号列を返す |
| `solutions`, `solutions_at_least` | 回り道を含む解数。確定した0または1を `solutions` に入れ、複数解では `null` と確認済みの下限を返す |
| `steps`, `elapsed`, `direction` | 既定の探索設定と自動選択された方向での手数・秒数・方向。秒数は CLI が計った列挙時間 |
| `empty_cells` | CLI の最初の解で、どの路も使わないマスの数 |

経路上の各マスから、その路の辺を使わずに空きマスを幅優先探索します。同じ路の別のマスに着けば、元の区間をその経路で置き換えられます。全面を使う解でも、同じ路の離れた2点の間に未使用の辺があれば検出します。このリポジトリの [`src/detour.rs`](../src/detour.rs)、および cspuz の `find_another_answer` と同じ判定です。[著作権表示と MIT 許諾文](LICENSE.detour)

`--timeout` は候補1件の CLI 起動から終了までの秒数で、既定は90秒です。打ち切った候補の記録は `status="timeout"` になり、山登りと選出では採用されません。

## 山登りと再開

`harden.py` は開始盤面の唯一性を再確認します。各試行では端を伸縮するか、隣の路を局所的に切ってその片側を端につなぎ、手がかりを移します。作った経路に回り道があればその場で棄却します。残りを CLI で検証し、唯一解で現在の最良値より `steps` が増えたときだけ採用します。

- `--seed` は山登りの種です。生成の種とは別に記録します。
- `--seconds` は起動1回の経過時間の上限です。`--iterations` を併用すると、その回の試行数も制限できます。
- `--out` に全試行の採否を `search.sqlite3`、最新の最良盤面を `best.json` として保存します。最大 `--jobs` 件の試行を番号順にまとめて確定し、採用時は経路・手数・親の試行番号も残します。
- 同じ入力・探索種・ソルバーの実行ファイル・出力先で再実行すると、最後に確定した試行の次から続きます。時間と並列数は変更できます。途中で終了しても、再開時にデータベースから `best.json` を復元します。別のビルドのソルバーで続ける場合は `best.json` を新しい探索の入力にできます。

Linux 24コアで1つの開始盤面を1時間強化する例です。既定のソルバーは候補1件につき最大512 MiBのメモ表を使うので、20並列ではメモ表用に約10 GiBが目安です。

```sh
nice -n 10 python3 harden.py work/pool15/sparse-15x15-13.json --seed 1001 \
  --seconds 3600 --jobs 20 --timeout 75 --out work/linux-climb15
```

## 本番の選出

| 役割 | 寸法（横×縦） | 選出条件 |
|---|---|---|
| `o15a`, `o15b` | 15×15 | 唯一解、0.05〜2秒 |
| `o15c` | 15×15 | 唯一解、解に空きマスが1つ以上 |
| `o20a`, `o20b`, `o20c` | 20×20 | 唯一解、10〜60秒 |
| `o19x16`, `o23x12` | 19×16、23×12 | 複数解、正規解の全列挙が30秒以内 |

時間は選出する機械で、既定設定の公開 CLI を1スレッドずつ順に実測します。長方形は CLI の出力にも正規解が複数現れる候補を優先し、回り道で複数解と確認できた候補も使えます。

`select.py` には生成ディレクトリ、個別の候補 JSON、山登りの出力ディレクトリをまとめて渡せます。山登りからは途中で採用した全盤面も対象になり、最良盤面が時間帯の上限を越えても、途中の候補を拾えます。番号の振り直し、鏡映、正方形の回転で同じ問題になる候補の重複を除きます。

要求した役割がすべて埋まると、役割名の `.txt` と `manifest.json` を出力します。不足する場合は役割名を表示して終了コード1を返します。`--roles o15c` のように個別にも出力でき、同じ出力先へ別の役割を追加できます。8役の候補収集から選出までのコマンドは [RESULTS.md](RESULTS.md) にあります。

## 種の記録と再現

候補形式 `numlin-refgen/1` は `width`、`height`、生成履歴 `origin`、解の経路列 `paths` を持ちます。マス番号は左上が0で、右へ1、下へ盤面の幅だけ増えます。`origin.method` と `origin.seed` が初期盤面を決め、`origin.mutations` が採用した変更を順に記録します。変更ごとに探索種 `search_seed`、試行番号 `trial`、その試行の乱数種 `seed` を残します。

選出時はこの履歴を再実行して経路を照合し、役割ごとの履歴、枠つきテキストの SHA-256、ソルバーの SHA-256、計測値をマニフェストに保存します。マニフェストだけで山登り後の盤面も再現できます。

```sh
nice -n 10 python3 gen.py --replay samples/manifest.json --role o15c --out work/replay15
nice -n 10 python3 check.py work/replay15/replay.json
```
