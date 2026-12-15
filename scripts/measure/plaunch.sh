#!/usr/bin/env bash
# 0.3.8 시험용 실행(비로그인 스크래치 프로필, 주인 앱과 함께 돌도록 YTLITE_ALLOW_MULTI)
#   bash plaunch.sh <exe> <profile-dir> [start-url]   추가 환경은 ENVX="A=1 B=2"
set -u
EXE=$1; P=$2; URL=${3:-https://www.youtube.com/watch?v=dQw4w9WgXcQ}; mkdir -p "$P/data"
taskkill //IM ytmusic-lite.exe //T //F > /dev/null 2>&1; sleep 2
(YTLITE_ALLOW_MULTI=1 YTLITE_DATA_DIR=$(cygpath -aw "$P/data") YTLITE_PROFILE_DIR=$(cygpath -aw "$P/wv2") YTLITE_LEGACY_DIR='C:\nonexistent' YTLITE_DEBUG_PORT=29431 \
 $( [ "$URL" = none ] && echo env -u YTLITE_START_URL || echo env YTLITE_START_URL="$URL" ) env ${ENVX:-} "$EXE" > "$P/app.log" 2>&1 &)
