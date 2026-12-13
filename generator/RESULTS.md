# 試運転の結果

2026年11月29日、macOS 26.2（arm64）、Python 3.9.6、rustc 1.99.0 で確認しました。公開版 `rowscan_dfs` のリビジョンは `a75970948164bc0982c03b0c85587b8bbfc8189d` です。release ビルドを使い、各 CLI は1スレッド・既定の探索設定、山登りは最大2ジョブで実行しました。

| 盤面 | 生成の種・方式 | 正規解数 | 回り道を含む解数 | 空きマス | steps | CLI 秒数 |
|---|---|---:|---:|---:|---:|---:|
| 7×7 開始盤面 | 3・余白型 | 1 | 1 | 1 | 4 | 0.000434 |
| 7×7 山登り後 | 3・余白型、探索種73 | 1 | 1 | 1 | 32 | 0.000347 |
| 15×15 `o15c` | 13・余白型 | 1 | 1 | 1 | 494 | 0.000663 |
| 15×15 全面型 | 0・全面型 | 1 | 1 | 0 | 0 | 0.000093 |

秒数は各1回の実測です。7×7の山登り後と `o15c` は選出時の値を載せました。枠つきテキストを CLI で解き直し、さらに生成履歴から再現した盤面でも解数・手数・SHA-256 の一致を確認しました。[7×7](samples/smoke.txt) · [o15c](samples/o15c.txt) · [生成履歴と計測値](samples/manifest.json)

## 保存・再開と回り道

7×7を探索種73で32試行ずつ2回実行しました。試行12で4から8 steps、再開後の試行35で8から32 steps に改善しました。64試行の内訳は採用2件、作った経路上で回り道を検出して棄却43件、CLIで非唯一と判明して棄却5件、唯一解で手数が増えず棄却14件でした。試行51の候補は36 steps でしたが、正規解が2個あったため採用されませんでした。

別の実行では、試行12の保存直後に Ctrl-C と同じ SIGINT を送りました。終了コードは130、SQLite の整合性検査は正常でした。同じ出力先でさらに8試行を実行すると通算20試行になり、保存した最良盤面の8 steps と唯一性も再確認できました。

自作の回り道試験5例で、空き行を経由する迂回と、全面盤で同一路の2マスが接する近道を検出しました。残る3例は、4本の別の路に囲まれた空き1マス、路の片側だけにつながる空き領域、全マスを使う平行な路です。いずれも別経路はありませんでした。公開 CLI が正規解1個を返す5×2でも、空き行から2解目の経路を見つけました。

`python3 -m unittest -v` は10件すべて成功しました。タイムアウトの扱い、確定済みデータベースからの `best.json` 復元、該当する候補が不足したときの選出、15×15の両方式も試験に含めています。[テストコード](test_refgen.py)

## 別の機械で8役を探す

以下は Linux 24コア用の Bash コマンドです。macOS Intel 16スレッドで回す場合は冒頭の `jobs=20` を `jobs=12` に変更します。この Mac で実測した範囲は上表までです。20×20の10〜60秒という条件は本番機の選出時に判定します。

隣に公開版 `rowscan_dfs` がある状態で、`generator/` から実行します。`first` は生成の開始種、`count` は各方式・寸法ごとの候補数です。

```bash
set -eu
jobs=20
first=0
count=64
out="work/production-$first"
mkdir -p "$out"

export CARGO_BUILD_JOBS=2
export RAYON_NUM_THREADS=2
nice -n 10 cargo build --locked --release --manifest-path ../../rowscan_dfs/Cargo.toml
export ROWSCAN_DFS="$PWD/../../rowscan_dfs/target/release/rowscan_dfs"

for width in 15 20; do
  pool="$out/pool-$width"
  for method in sparse full; do
    nice -n 10 python3 gen.py --method "$method" --width "$width" --height "$width" \
      --seed "$first" --count "$count" --out "$pool"
  done
  nice -n 10 python3 check.py "$pool" --jobs "$jobs" --timeout 75 > "$out/check-$width.jsonl"

  # 実測 steps の多い唯一解から、異なる開始盤面を最大3個選ぶ
  python3 - "$out/check-$width.jsonl" > "$out/starts-$width.txt" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as stream:
    rows = [row for row in map(json.loads, stream) if row.get("unique")]
if not rows:
    raise SystemExit("開始盤面がありません。first を変えるか count を増やしてください。")
seen = set()
for row in sorted(rows, key=lambda row: -row["steps"]):
    if row["sha256"] not in seen:
        print(row["input"])
        seen.add(row["sha256"])
        if len(seen) == 3:
            break
PY

  seconds=900
  if [ "$width" = 20 ]; then seconds=3600; fi
  while IFS= read -r board; do
    name=${board##*/}
    nice -n 10 python3 harden.py "$board" --seed "$((60000 + width + first))" \
      --seconds "$seconds" --jobs "$jobs" --timeout 75 --out "$out/climb-${name%.json}"
  done < "$out/starts-$width.txt"
done

for width in 19 23; do
  height=16
  if [ "$width" = 23 ]; then height=12; fi
  for method in sparse full; do
    nice -n 10 python3 gen.py --method "$method" --width "$width" --height "$height" \
      --seed "$first" --count "$count" --out "$out/pool-${width}x${height}"
  done
done

nice -n 10 python3 select.py "$out"/climb-* "$out"/pool-* \
  --timeout 75 --out "$out/reference"
```

最後のコマンドは1スレッドで順に計測し、8役がそろうと `reference/o15a.txt` など8個のテキストと `reference/manifest.json` を書き出します。同じ設定で `harden.py` を再実行すると、その開始盤面の探索時間を追加できます。別の生成種も試す場合は `first` を変えて別バッチを作り、選出時に両方の候補を渡せます。

```sh
nice -n 10 python3 select.py work/production-*/climb-* work/production-*/pool-* \
  --timeout 75 --out work/reference
```
