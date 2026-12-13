#!/bin/bash
# 大盤 少ヒント（点対称・外側 2 行空き）を、組数を段階的に下げながら直接生成する。
# usage: stepgen.sh CLI THREADS N...   （作業ディレクトリで実行。出力は few_N_K.txt、検証は stream.py が 1 問ずつ）
# 各サイズで 0.9n 付近から 2 組ずつ下げ（点対称・全マス通過では組数の偶奇は n と同じ）、0.65n まで。
# 各段は 3 型か 40 分まで。ある段で 1 問もできなければ、そのサイズはそこで打ち切る。
# 「隣接なし（-a）」と「外側 2 行空き（-e 2）」を同時に付けると生成がほぼ止まるので、-a は付けない。
G=$1; J=$2; shift 2
D=$(dirname "$0")/distinct.py
for n in "$@"; do
  k=$(( (n*90+50)/100 )); [ $(( (k-n) % 2 )) -ne 0 ] && k=$((k-1))
  lo=$(( (n*65+50)/100 ))
  while [ $k -ge $lo ]; do
    f=few_${n}_$k.txt
    NLGEN_COUNT=1 nice -n 10 $G nl-gen -h $n -w $n -j $J -s 180 -e 2 --min-clue $k --max-clue $k --fast-sym --turn-bias --min-turn-ratio 0.20 --max-long-run 0.35 -p > $f 2> few_${n}_$k.err &
    pid=$!; t=0; c=0
    while kill -0 $pid 2>/dev/null; do
      sleep 30; t=$((t+30)); c=$(python3 $D $f); echo "$n×$n・$k 組 $(date +%H:%M) $c" > few.progress
      if [ $c -ge 3 ] || [ $t -ge 2400 ]; then kill $pid; break; fi
    done
    wait $pid 2>/dev/null
    c=$(python3 $D $f)
    echo "$(date +%F\ %T) $n $k types $c ${t}s" >> few.log
    [ $c -eq 0 ] && break
    k=$((k-2))
  done
done
echo DONE > few_step.done
