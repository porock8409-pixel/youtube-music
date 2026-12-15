#!/usr/bin/env bash
# 미니 막대 가림 시험 한 번: 보통 창(zprobe-host)을 전경으로 → 동작 → 3초 동안 가림 기록 → 막대 자리 캡처
#   bash zcase.sh <case> <out-dir> <tag>
set -u
D=$(cd "$(dirname "$0")" && pwd); Z="powershell -NoProfile -File $D/zprobe.ps1"
CASE=$1; OUT=$2; TAG=$3; mkdir -p "$OUT"
HOSTX=${HOSTX:-700}; HOSTY=${HOSTY:-400}
$Z -Action click -X $HOSTX -Y $HOSTY; sleep 0.8
case $CASE in
  start-esc)     $Z -Action keys -Keys "LWIN"; sleep 0.8; $Z -Action keys -Keys "ESC" ;;
  start-twice)   $Z -Action click -X 548 -Y 1050; sleep 1.0; $Z -Action click -X 548 -Y 1050 ;;
  win-twice)     $Z -Action keys -Keys "LWIN"; sleep 0.8; $Z -Action keys -Keys "LWIN" ;;
  search)        $Z -Action keys -Keys "LWIN+S"; sleep 1.2; $Z -Action keys -Keys "ESC" ;;
  widgets)       $Z -Action keys -Keys "LWIN+W"; sleep 1.5; $Z -Action keys -Keys "ESC" ;;
  notif)         $Z -Action keys -Keys "LWIN+N"; sleep 1.2; $Z -Action keys -Keys "ESC" ;;
  quick)         $Z -Action keys -Keys "LWIN+A"; sleep 1.2; $Z -Action keys -Keys "ESC" ;;
  big-start-esc) $Z -Action click -X ${BIGX:-300} -Y ${BIGY:-300}; sleep 0.8; $Z -Action keys -Keys "LWIN"; sleep 0.8; $Z -Action keys -Keys "ESC" ;;
  alttab)        $Z -Action keys -Keys "ALT+TAB" ;;
  taskbar)       $Z -Action click -X ${TBX:-1500} -Y 1050 ;;
  tb-start-esc)  $Z -Action click -X ${TBX:-1500} -Y 1050; sleep 0.8; $Z -Action keys -Keys "LWIN"; sleep 0.8; $Z -Action keys -Keys "ESC" ;;
  tb-start-twice) $Z -Action click -X ${TBX:-1500} -Y 1050; sleep 0.8; $Z -Action click -X 548 -Y 1050; sleep 1.0; $Z -Action click -X 548 -Y 1050 ;;
  start-click-esc) $Z -Action click -X 548 -Y 1050; sleep 1.0; $Z -Action keys -Keys "ESC" ;;
esac
$Z -Action watch -Seconds 3 -Every 50 > "$OUT/$TAG.watch.txt"
$Z -Action state > "$OUT/$TAG.state.txt"
$Z -Action shot -Out "$(cygpath -w "$OUT")\\$TAG.png" -Rect "0,1010,900,1080" > /dev/null
echo "$TAG: $(tr '\n' ' ' < "$OUT/$TAG.watch.txt" | sed 's/  */ /g') | $(grep -o 'fg: .*' "$OUT/$TAG.state.txt" | cut -c1-80)"
