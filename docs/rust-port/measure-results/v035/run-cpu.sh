cd /c/Users/FURSYS/orca/workspaces/youtube-music/rust-webview2-prototype
R=measure-results/v035/cpu
for n in 1 2; do
  for v in 034 035; do EXE=measure-results/v035/b$v/ytmusic-lite.exe bash scripts/measure/run-session.sh lite $R/$v-$n 30 3 60; done
done
EXE=measure-results/v035/b035/ytmusic-lite.exe bash scripts/measure/render-cost.sh $R/render 30 3 60
