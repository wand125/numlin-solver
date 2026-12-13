# 点対称の問題を作る

*This document is in Japanese. An English outline is in the [repository README](../../README.md#generator).*

数字の配置が点対称で、答えがひとつに決まるナンバーリンクを作る流れです。盤面を作る部分は、semiexp さんの [puzrs](https://github.com/semiexp/puzrs)（MIT）のナンバーリンク生成器に手を入れて使います。puzrs の本体はこのリポジトリに含めず、差分だけを置いています。

| ファイル | 内容 |
|---|---|
| [numberlink-generator.patch](numberlink-generator.patch) | puzrs の `1140a61c93989f006482a5086f219eca035f9ab6` に当てる差分（`src/cli/` の 2 ファイルと `src/numberlink/` の 6 ファイル） |
| [RESULTS-fast-sym.md](RESULTS-fast-sym.md) | 少ない組数の点対称の配置を速く探す `--fast-sym` の説明と測定 |
| [RESULTS-varied.md](RESULTS-varied.md) | 単調でない解を作る `--turn-bias` と形の条件の説明と測定 |
| [RESULTS-screening.md](RESULTS-screening.md) | 大きい盤の唯一性判定を SAT に替える指定と、別解を安く見つける検査の説明と測定 |

## 準備

生成器（puzrs）、DFS のソルバー（rowscan_dfs）、SAT のソルバー（cspuz_core の `numlin_sat`）の 3 つをビルドします。以下はこのリポジトリの隣に取得する例です。

```sh
git clone https://github.com/semiexp/puzrs ../../../puzrs
git -C ../../../puzrs checkout 1140a61c93989f006482a5086f219eca035f9ab6
git -C ../../../puzrs apply "$PWD/numberlink-generator.patch"
cargo build --release --manifest-path ../../../puzrs/Cargo.toml --bin cli

git clone https://github.com/wand125/rowscan_dfs ../../../rowscan_dfs
git -C ../../../rowscan_dfs checkout a75970948164bc0982c03b0c85587b8bbfc8189d
cargo build --locked --release --manifest-path ../../../rowscan_dfs/Cargo.toml

git clone --recursive https://github.com/wand125/cspuz_core ../../../cspuz_core
git -C ../../../cspuz_core checkout 1ce42c5d53bc5d604e09abb7b34aa3596b4bd13d
git -C ../../../cspuz_core submodule update --init --recursive
cargo build --release --manifest-path ../../../cspuz_core/Cargo.toml -p cspuz_solver_backend --bin numlin_sat
```

以降の例では、3 つの実行ファイルを次の名前で呼びます。

```sh
NLGEN=../../../puzrs/target/release/cli
RS=../../../rowscan_dfs/target/release/rowscan_dfs
SAT=../../../cspuz_core/target/release/numlin_sat
```

## 生成器に足したもの

`cli nl-gen` に次の指定を足しました。

| 指定 | 意味 |
|---|---|
| `--min-clue K` | 数字の組の数の下限（上限は元からある `--max-clue K`） |
| `--fast-sym` | 少ない組数の対称な配置を先に探す探索に切り替える |
| `--turn-bias` | `--fast-sym` で埋まった配置の一部を埋め直し、曲がりが多く直線が短い解に寄せる |
| `--min-turn-ratio F` | 解の曲がり率の下限 |
| `--max-long-run F` | 解の長直線率の上限 |
| `--seed N` | 最初の試行の種。試行ごとに 1 ずつ増える |
| `--attempts N` | 全ワーカーの合計で N 回試したら止める |
| `--search-stats` | 失敗した探索がどの規則・どの深さで止まったかを出す |

元からある指定はそのまま使えます。`-h`・`-w` は盤の大きさ、`-j` はスレッド数、`-s 180` は点対称、`-s 90` は 90° 回しても重なる配置（全マスを通る解では、一辺と組の数がどちらも偶数のときだけ作れます）、`-a` は隣り合う数字なし、`-e N` は外周 N 列に数字なし、`-m` は最短経路長、`-p` は所要時間の内訳の表示です。できた盤面は標準出力に出ます。

`cli nl-sol` は、標準入力の解（線番号の図）に別解の検査だけを行います。

環境変数 `NLGEN_COUNT=1` は試行の内訳を標準エラーに出します。`NLGEN_NO_CROSS=1` は中央の横線へ誘導する既定の動作を外します。横縞の盤が増えるときに使います。20×20 以上では、唯一性の厳密判定を SAT に替える `NLGEN_EXACT=sat` と、別解を安く見つける `NLGEN_LOCAL_SCREEN=1`・`NLGEN_WINDOW=…` を使います。[RESULTS-screening.md](RESULTS-screening.md)

## 盤面の条件

作った盤は次の条件で選びます。

- **唯一解**: 全部のマスを通る解がちょうど 1 個で、空きマスを残す解がないこと。`puzrs_import.py` が rowscan_dfs で確かめ、時間切れのときは `numlin_sat` で確かめ直します。SAT では `--short-only` で空きマスを残す解がないこと、`--full-cover --max 2` で全マスを通る解が 1 個であることを見ます。
- **対称**: 点対称にするのは数字の位置だけです。番号の割り当てと解の線は対称にしません。
- **単調でない解**（[shape.py](../shape.py)）: 曲がり率（曲がり角の数 ÷ 線が通るマスの数）が 0.20 以上、長直線率（盤の幅の半分以上の直線に属するマスの数 ÷ 線が通るマスの数）が 0.35 以下。10×10・6 組のような小さく組の少ない盤だけ、長直線率を 0.5 まで許します。

`shape.score` は盤を 0〜100 で採点します。複数解は 0 です。唯一解は、曲がり率、長直線率、組の少なさ、難しさ、盤の大きさ、数字が隣り合わないこと、数字が壁から離れていること、回り道率の 8 項目の平均です。難しさは `numlin_sat --full-cover --stats --max 2` が出す conflicts で測ります。引数 `hand` に手筋の難しさ（[research/assist](../../research/assist/README.md)）を渡すと、conflicts の項との平均になります。人は全マスを通ると仮定して解けるので、空きマスを残す解を探す時間では測りません。

## 流れ

```sh
# 1. 生成（20×20、16〜20 組、点対称、外周 1 列は数字なし）
NLGEN_NO_CROSS=1 $NLGEN nl-gen -h 20 -w 20 -j 4 -s 180 -e 1 --min-clue 16 --max-clue 20 \
  --fast-sym --turn-bias --min-turn-ratio 0.20 --max-long-run 0.35 -p > work/gen20.txt

# 2. 似た配置を 1 つにまとめる
python3 ../distinct.py work/gen20.txt --keep work/types20.txt

# 3. 解き直して唯一解だけを残し、解と形の値を記録する
python3 ../puzrs_import.py work/types20.txt --solver $RS --sat $SAT --jobs 2 --out work/boards20.jsonl
```

| スクリプト | 役割 |
|---|---|
| [distinct.py](../distinct.py) | 回転・鏡映で数字の位置がほぼ重なる盤を同じ型とみなし、型ごとに 1 問にする |
| [puzrs_import.py](../puzrs_import.py) | 生成器の出力を枠つきテキストにし、DFS と SAT で唯一性を確かめ、解・曲がり率・長直線率を記録する |
| [hard_pick.py](../hard_pick.py) | 全マス通過の SAT の conflicts が多い順に、型ごとに難しい盤を選ぶ |
| [reduce_clues.py](../reduce_clues.py) | 端どうしが接する 2 本の線をつなぎ、唯一解のまま組を減らす |
| [reduce_live.py](../reduce_live.py) | 目標の組数まで段階的に減らし、条件を満たす途中の盤もすべて記録する |
| [climb.py](../climb.py) | 盤の大きさ・組数・指定を 1 ラウンドずつ変え、`shape.score` が高い条件へ寄せていく |
| [stepgen.sh](../stepgen.sh) | 大きい盤で、組数を 2 ずつ下げながら生成を続ける |
| [stream.py](../stream.py) | 動いている生成器の出力を見張り、新しい型の盤をすぐ検証に回す |
| [retry_timeouts.py](../retry_timeouts.py) | SAT の判定が時間切れになった候補を、長い制限で判定し直す |
| [screen_local.py](../screen_local.py) | 候補の URL の一覧に、別解を安く見つける検査（`cli nl-sol`）をかける |
| [prune_timeouts.py](../prune_timeouts.py) | 検査で不採用になった候補を、回し直しの待ち行列から外す |

各スクリプトの引数は、ファイル冒頭の説明と `--help` にあります。`climb.py --fixed` は条件を動かさず、`--start` の指定のまま生成を続けます。`reduce_live.py`・`climb.py`・`stream.py`・`retry_timeouts.py` は、通った盤を `live/タグ_大きさ.jsonl` に 1 行ずつ足します。

## ライセンス

差分は puzrs の派生物で、puzrs と同じ MIT ライセンスです。puzrs の著作権表示（Copyright (c) 2017 semiexp）は、差分を当てる先の `LICENSE` にあります。[THIRD_PARTY.md](../../THIRD_PARTY.md)
