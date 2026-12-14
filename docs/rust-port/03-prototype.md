# 3. 시제품 구현 범위 (`rust-lite/`)

구성: `src/main.rs`(창·WebView·트레이·이벤트 루프), `src/inject.js`(preload 이식) + `src/services.js`(검색·라이브러리), `src/data.rs`(데이터·이관·재생목록), `src/smtc.rs`(미디어 키), `src/ui.rs` + `src/bridge.js`(미니 플레이어·가사 팝업, 0.2.0), `src/lyrics.rs`(가사 검색, 0.2.0).
의존성: tao 0.38, wry 0.58(WebView2), tray-icon 0.28(muda 메뉴), image(png), serde_json, windows 0.62, (0.2.0) ureq 3(native-tls = SChannel), regex-lite, rfd(파일 대화상자).

## 구현됨

| 항목 | 내용 | 확인 |
|---|---|---|
| 로그인 유지 | 전용 WebView2 프로필 `%LOCALAPPDATA%\YouTubeMusicLite\WebView2` | 로그인 화면(accounts.google.com)까지 이동 확인. 실제 로그인은 주인이 다른 PC에서 시험(포터블 zip) |
| 재생 | www.youtube.com, autoplay 허용 | CDP로 `paused:false`, `currentTime` 진행 확인 |
| 트레이/최소화 백그라운드 재생 | 닫기(X)·최소화(곡 있을 때) → 창 숨김 + `IsVisible=false` + 메모리 Low | 숨긴 뒤 20초에 `currentTime` +20초, 측정 b 구간 전후 진행 확인 |
| 트레이 메뉴 | 곡 정보, 재생/일시정지·다음·이전, 즐겨찾기(추가/삭제/재생), 최근 재생, 재생목록(커스텀 큐 재생/끄기), 음악 전용 모드, 창 열기, 종료. 좌클릭 = 창 토글 | 수동 확인 대상(README 체크리스트) |
| 광고 스킵, 음악 전용 모드, YouTube 자동재생 유지, 곡 끝 멈춤 안전망 | preload.js 로직 이식 | 음악 전용 모드: `quality: "tiny"` 확인 |
| 커스텀 큐 재생 | playlists.json 재생목록 → 곡 끝(`ended`) 때 다음 곡, 다음/이전도 큐 순서, 큐 중 YouTube 자동재생 OFF | 합성 데이터 단위 테스트만(실재생 큐 순환은 미확인) |
| 기존 데이터 이관 | 첫 실행 때 `%APPDATA%\youtube-music\*.json` 복사(읽기 전용), queue.json 변환 | `cargo test` 4건 통과(원본 바이트 불변 확인 포함). 이 PC엔 기존 데이터 없음 |
| 미디어 키/SMTC | `ISystemMediaTransportControlsInterop::GetForWindow` → 재생/일시정지/다음/이전 + 제목·아티스트·썸네일 | 실측: WebView2 158도 mediaSession으로 **자체 SMTC 세션**을 만든다 → 중복 방지로 `HardwareMediaKeyHandling` 끄고 우리 세션 1개만(`smtc-sessions.ps1`로 확인). 트레이 숨김 상태에서 미디어 키 재생/일시정지·재개·다음 곡 동작 확인 |
| 재생 복원 | 마지막 곡 + 위치(`config.lastPosition`; 10초마다 보고, 숨김·일시정지·종료 때와 1분마다 저장) → 시작 URL `&t=초` | 일시정지(21초) → 강제 종료 → 재시작 시 `&t=21s`로 재생 확인 |
| 싱글 인스턴스 | 이름 있는 뮤텍스, 두 번째 실행은 기존 창 표시 | |
| WebView2 런타임 없음 안내 | 시작 때 `webview_version()` 실패 → 안내 창 + 설치 페이지 열기 | `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`를 없는 폴더로 줘서 흉내: WebView 프로세스 없이 안내 창만 뜸. 실제 런타임 없는 PC는 미시험 |

| 미니 플레이어 · 가사 팝업 6탭 (0.2.0) | 기존 HTML 그대로 두 번째·세 번째 WebView, 가사 LRCLIB→Netease·동기화·싱크 보정, 재생목록 편집·보내기/가져오기, 검색, 라이브러리 가져오기 | [07-mini-lyrics.md](07-mini-lyrics.md) |

## 빠진 것 (우선순위는 `06-priorities.md`)

메인 창 가사 패널(Ctrl+L), 가사 후보 고르기 화면(기존판에도 화면 없음), MV→음원 전환, 전역 단축키(Ctrl+M/L), 온보딩 창, 자동 업데이트, 리사이즈 중 pause 방지 해킹(WebView2에서 재현 안 됨 — BrowserView `setBounds` 문제였음), 메인창 커스텀 타이틀바(뒤로/앞으로/홈 — 시제품은 기본 창 틀 사용).

## 시험용 환경 변수

`YTLITE_DATA_DIR`, `YTLITE_PROFILE_DIR`, `YTLITE_LEGACY_DIR`(이관 시험용 복사본), `YTLITE_START_URL`, `YTLITE_DEBUG_PORT`(127.0.0.1 원격 디버깅 — 측정 전용), `YTLITE_INNER=1280x684`, `YTLITE_NO_LOWMEM`, `YTLITE_NO_SMTC`, `YTLITE_ALLOW_MULTI`. 인자: `--tray`(첫 재생 2초 뒤 트레이로).
