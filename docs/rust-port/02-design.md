# 2. 설계 검토: Rust + WebView2

## 선택: wry + tao 직접 사용 (Tauri 2 아님)

| 기준 | Tauri 2 | wry + tao 직접 (선택) |
|---|---|---|
| 이 앱의 모양 | 로컬 HTML UI + 명령 IPC가 중심인 앱에 맞춤 | 원격 페이지(youtube.com) 하나 + 트레이가 중심 → 프레임워크 기능 대부분 안 씀 |
| WebView2 세부 제어 | `with_webview`로 컨트롤러를 꺼낼 수 있으나 한 단계 돌아감 | `WebViewExtWindows::controller()`로 바로 `SetIsVisible`, `set_memory_usage_level` |
| 의존성·빌드 | tauri-build, tauri.conf.json, capability/ACL, 번들러 | 크레이트 6개(tao, wry, tray-icon, image, serde_json, windows) |
| 결과물 | 수 MB | **release exe 872 KB** (opt-level=s, LTO, strip) |
| 트레이·단축키·업데이트 | 공식 플러그인 있음 | 같은 계열 크레이트(tray-icon/muda, global-hotkey) 직접 사용. 업데이트는 별도 구현 필요 |

tao/wry/tray-icon은 Tauri 팀의 하위 크레이트라 나중에 Tauri로 옮기기도 쉽다. 로컬 UI(미니 플레이어·가사 팝업)를 많이 옮기게 되면 Tauri 2로 갈아타는 것을 다시 검토한다.

## 주입 스크립트(preload) 이관

| Electron | WebView2(wry) |
|---|---|
| `preload.js` (격리 월드 + `contextBridge.executeInMainWorld`) | `with_initialization_script_for_main_only(js, true)` → `AddScriptToExecuteOnDocumentCreated`, **최상위 프레임만**, 문서 생성 시점(document-start)에 **메인 월드**에서 실행 → 플레이어 API를 직접 호출 |
| `ipcRenderer.send(ch, data)` | `window.ipc.postMessage(JSON.stringify({t, ...}))` → Rust `with_ipc_handler` → 이벤트 루프 |
| `webContents.send(ch)` / `executeJavaScript` | `webview.evaluate_script("window.__ytl.cmd(name, arg)")` |
| `ipcRenderer.sendSync('config:get-audio-only')` | 스크립트 생성 때 문자열 치환(`__AUDIO_ONLY__`) + 매 페이지 로드 완료 때 `cmd('audioOnly', …)` 재동기화 |
| `did-finish-load`에서 visibility 위장 | 스크립트 안에서 `load` 이벤트 때 위장(같은 시점) |
| `will-navigate`/`setWindowOpenHandler` | `with_navigation_handler`(youtube/google 계열 도메인만) / `with_new_window_req_handler`(거부) |

주의: 메인 월드라 페이지 스크립트가 `window.__ytl`·`window.ipc`를 볼 수 있다. 내보내는 것은 재생 제어 명령뿐이고 호스트는 받은 JSON의 `t` 값만 처리하므로(파일·셸 접근 없음) 위험은 낮다.

## 트레이 · 전역 단축키 · 미디어 키(SMTC)

- 트레이: `tray-icon` + `muda` 메뉴. 곡이 바뀔 때마다 메뉴를 다시 만든다(기존판 `updateTrayMenu`와 같은 방식). 좌클릭 = 창 표시/숨김.
- 전역 단축키: `global-hotkey` 크레이트(RegisterHotKey). 기존판의 Ctrl+W 전역 등록은 다른 앱의 Ctrl+W를 가로채므로 옮기지 않는다(창 안 단축키로 처리).
- 미디어 키/SMTC: 두 가지 길.
  1. WebView2 자체 동작에 맡김 — 페이지의 `navigator.mediaSession`. WebView2의 SMTC 연동 여부는 런타임 버전에 따라 다르므로 실측 필요(이번엔 측정 우선이라 미확인).
  2. 확실한 방법: `windows` 크레이트로 `SystemMediaTransportControls`(ISystemMediaTransportControlsInterop::GetForWindow)를 직접 붙이고 버튼 이벤트를 `__ytl.cmd('playPause'|'next'|'prev')`로 연결, 메타데이터(제목·아티스트·썸네일)는 `meta` 메시지로 갱신. 하드웨어 미디어 키·잠금화면·볼륨 오버레이가 모두 이 경로로 온다. (우선순위 표 1순위)

## 백그라운드/최소화 시 재생 끊김 방지

- WebView2는 호스트가 `ICoreWebView2Controller.IsVisible=false`를 주면 페이지를 hidden으로 보고 렌더링·합성을 멈춘다. **오디오 재생은 계속**되고, Chromium의 "강한 타이머 스로틀링"은 소리 나는 페이지에는 걸리지 않는다. → 시제품은 최소화(곡이 있을 때)·닫기 때 창을 숨기고 `IsVisible=false` + `MemoryUsageTargetLevel=Low`로 보낸다. 기존판 v3.7.0의 "숨긴 창 백그라운드화"와 같은 효과를 WebView2 API 한 줄로 얻는다.
- YouTube가 hidden 상태에 반응하지 않게 `load` 뒤 `document.hidden/visibilityState` 위장(기존판과 같음). 실측: 트레이로 숨긴 뒤 20초 동안 `currentTime`이 20초 진행(`05-measurement.md`).
- 기존판 실측 문제(한 번도 안 그려진 페이지는 곡 끝에서 다음 곡으로 못 넘어감)에 대비해 같은 안전망을 옮김: 곡 끝 3초째 멈춰 있으면 `stuck` → 3초 동안만 `IsVisible=true`.
- `--tray`로 시작하면 첫 재생 시작 2초 뒤 트레이로 숨긴다(페이지를 한 번은 그린 뒤 숨김 — 기존판 `holdYoutubeRendering`의 단순판).
- 위험: 5분 이상 숨긴 *무음* 페이지는 스로틀링이 강해진다 → 일시정지 상태에서 오래 숨긴 뒤 재개 시 반응이 늦을 수 있음(미검증).

## 사용자 데이터 이관

- 시제품 폴더: `%APPDATA%\YouTubeMusicLite\`(JSON), WebView2 프로필: `%LOCALAPPDATA%\YouTubeMusicLite\WebView2\`. 기존판 폴더와 완전히 분리.
- 첫 실행(시제품 `config.json` 없음) 때 `%APPDATA%\youtube-music\`의 `config.json, history.json, playlists.json, queue.json, lyrics-sync.json, lyrics-selection.json`을 **읽어서 복사**(원본은 열기만 함, 깨진 JSON은 건너뜀). 형식은 그대로 유지 → 즐겨찾기(`config.favorites`), 최근 재생, 재생목록이 바로 트레이 메뉴에 뜬다. `queue.json`만 있는 옛 데이터는 기존판과 같은 방식으로 재생목록 하나로 변환.
- **로그인 쿠키는 옮기지 않는다**: Electron(Chromium) 프로필의 쿠키 DB를 WebView2 프로필에 넣는 것은 형식·암호화 키(Local State의 DPAPI 래핑 키)가 달라 불안정하고 보안상 바람직하지 않다 → 시제품에서 한 번 다시 로그인.
- 시험: `YTLITE_LEGACY_DIR`로 복사본 폴더를 가리켜 시험(`cargo test` — 원본 바이트가 바뀌지 않는지 확인 포함).
