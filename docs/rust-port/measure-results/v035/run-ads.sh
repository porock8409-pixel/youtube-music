cd /c/Users/FURSYS/orca/workspaces/youtube-music/rust-webview2-prototype
export EXE=measure-results/v035/ytmusic-lite.exe PROC=ytmusic-lite HIDE_AFTER=15
bash scripts/measure/songend-check.sh measure-results/v035 ads035 dQw4w9WgXcQ 900 1
ENVX="YTLITE_NO_RENDER_HOLD=1" bash scripts/measure/songend-check.sh measure-results/v035 adsnorender dQw4w9WgXcQ 600 1
