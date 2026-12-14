# 1. 기능 목록 대조 (매뉴얼 ↔ 코드, 기준 `windows` v3.7.0 e7b7c23)

대조 대상: `260316 YouTube Music Desktop App 사용자 매뉴얼.md`(본문 표기 v3.3.0), `main.js`(3497줄), `preload.js`, `preload-ui.js`, `renderer/`.

전제: 이 앱은 **music.youtube.com이 아니라 www.youtube.com**(일반 YouTube)을 숨긴 BrowserView로 띄우고, 그 위에 미니 플레이어·가사·큐를 얹은 구조다(`DEFAULTS.startUrl`, `preload.js` 셀렉터, `main.js:581` 주석 "이 앱 사용자는 일반 YouTube 환경"). 시제품도 같은 URL·셀렉터를 쓴다.

| 기능 | 매뉴얼 | 코드 | 판정 | 코드 위치 / 비고 |
|---|---|---|---|---|
| 백그라운드 재생 | 있음 (§1) | 구현 | 일치 | `preload.js` visibility 위장 + `main.js` did-finish-load 재위장. v3.7.0부터 메인창 숨김 시 렌더링 중단(backgroundThrottling 기본값) + `holdYoutubeRendering`(로드~재생 시작 2초 뒤까지 투명 창으로 그리기) + `media:stuck-at-end` 안전망 |
| 미니 플레이어 | 있음 (§2, 컴팩트/확장, 드래그, Ctrl+휠 투명도, 미들클릭 전환, 우클릭 메뉴) | 구현 | 대체로 일치 | `createMiniPlayer`, `MINI_SIZES`(360×72 / 360×300), `mini:*` IPC, `renderer/mini-player.html`. 매뉴얼의 **PIP 버튼은 코드에 없음**(불일치). 코너 스내핑·위치 리셋은 코드에만 있음 |
| 가사 | 있음 (§3, LRCLIB, 동기화 하이라이트, 클릭 점프, ±0.5초 보정) | 구현 | 일치(+α) | LRCLIB(`main.js:2910~`) + **Netease 폴백**(매뉴얼에 없음), `parseLRC` → **동기화 가사 있음**(synced), 곡별 싱크 보정 `lyrics-sync.json`, 곡별 가사 후보 선택 `lyrics-selection.json`(매뉴얼에 없음). Ctrl+L 메인창 사이드 패널 |
| 가사 팝업 탭 | "5개 탭" | **6개 탭** | 불일치 | 가사/재생목록/즐겨찾기/히스토리/검색 + **라이브러리**(v3.6.0, 매뉴얼에 없음) |
| 커스텀 큐(재생목록) | 있음 (§4, 단일 큐, `queue.json`) | 구현(다중 재생목록) | 불일치 | `playlists.json` 다중 재생목록(생성/이름변경/복제/정렬/보내기·가져오기 `.ytpl.json`). 옛 `queue.json`은 첫 실행 때 `playlists.json`으로 변환 후 `queue.json.bak`으로 바꿈. 큐 재생 중 YouTube 자동재생 OFF, `media:ended`로 다음 곡 |
| 광고 자동 스킵 | 있음 (§5, AD 표시) | 구현 | 일치 | `preload.js skipAds()` 2초 폴링: 건너뛰기 버튼 클릭, 없으면 `currentTime = duration` |
| 시스템 트레이 | 있음 (§6) | 구현 | **불일치** | 매뉴얼: 더블클릭=메인창, 메뉴에 재생/일시정지·다음·이전·음소거·미니 토글·가사·PIP. 코드: **좌클릭=미니 플레이어**, 메뉴는 곡 정보/즐겨찾기/최근 재생/재생목록/설정/종료뿐(재생 제어·음소거·PIP 없음). 닫기(X)=트레이로 숨김은 일치 |
| 즐겨찾기 | 있음 (§7, `favorites.json`) | 구현 | 저장 위치 불일치 | 실제로는 `config.json`의 `favorites` 배열(`getConfig('favorites')`). `favorites.json` 파일은 없음 |
| MV → 음원 전환 | 있음 (§8, 기본 OFF) | 구현 | 일치 | `tryRedirectToAudio` — InnerTube 검색으로 "official audio" 찾아 이동. 트레이 설정 > 실험적 기능 |
| 플레이리스트 import | 없음(매뉴얼 v3.3.0) | 구현 (v3.6.0) | 매뉴얼 누락 | 로그인된 세션으로 `youtube.com/feed/playlists` HTML의 `ytInitialData` 파싱 → 앱 재생목록으로 가져오기(`library:*` IPC). 검색 탭의 "플레이리스트 전체 추가"는 매뉴얼에 있음 |
| 음악 전용 모드 | 없음 | 구현 (v3.7.0, 기본 ON) | 매뉴얼 누락 | 곡마다 최대 3회 `setPlaybackQualityRange(최저)`; OFF일 때만 AV1 코덱 차단 |
| 30fps 제한 | 없음 | **제거됨** | — | de26425에서 `setFrameRate(30)` 추가 → v3.7.0에서 "오프스크린 전용이라 효과 없음"으로 삭제. 현재 코드에 없음 |
| 단축키 | Ctrl+L, Ctrl+M, Ctrl+휠 | 구현(전역) | 대체로 일치 | `globalShortcut`: Ctrl+M(미니), Ctrl+L(가사), **Ctrl+W(메인창 숨김, 매뉴얼에 없음)**. 모두 *전역* 등록이라 앱이 숨겨져 있어도 다른 앱의 Ctrl+W/L/M을 가로챈다(부작용) |
| 미디어 키 / SMTC | 없음 | **명시 코드 없음** | — | Chromium 기본 Hardware Media Key Handling + YouTube의 `navigator.mediaSession`에 기대는 상태(이번에 실측 안 함) |
| 재생 복원 | 없음 | 구현(부분) | 매뉴얼 누락 | 시작 시 `history.json`의 마지막 곡을 `&autoplay=1`로 로드(재생 위치는 복원 안 함, 처음부터) |
| 자동 업데이트 | 없음(FAQ에 "새 설치 파일 실행") | 구현 | 매뉴얼 누락 | `electron-updater` GitHub provider, 30초 뒤 첫 확인 후 6시간마다, 다운로드는 사용자 확인 후 |
| 온보딩 | "첫 실행 시 YouTube 화면" | 구현(별도 온보딩 창) | 불일치 | `onboarding.html`, `onboardingComplete` |
| 싱글 인스턴스 | 없음 | 구현 | — | 두 번째 실행 → 미니 플레이어 표시 |
| 데이터 위치 | `%APPDATA%\youtube-music\` | 같음 | 파일 목록 불일치 | 아래 표 |

## 사용자 데이터 (실제 코드 기준)

폴더: `%APPDATA%\youtube-music\` (Electron `app.getPath('userData')`, package.json `name`). 모두 UTF-8 JSON.

| 파일 | 형식 | 내용 |
|---|---|---|
| `config.json` | 객체 | `window`, `miniPlayer{position,marquee,marqueeSpeed,opacity,mode,visible}`, `startUrl`, `closeToTray`, **`favorites[]`** `{title,artist,thumbnail,videoId,url,addedAt}`, `audioOnlyMode`, `autoAudioRedirect`, `onboardingComplete`, `updaterToken`(있으면) |
| `history.json` | 배열(최대 50) | `{title,artist,thumbnail,videoId,url,playedAt}` |
| `playlists.json` | `{version:1, activePlaylistId, playlists:[{id,name,createdAt,updatedAt,songs:[{videoId,title,artist,thumbnail,url}]}]}` | 커스텀 큐/재생목록 |
| `queue.json` → `queue.json.bak` | 배열 | v3.x 이전 단일 큐. 첫 실행 때 변환 |
| `lyrics-sync.json` | `{videoId: offsetSec}` | 곡별 가사 싱크 |
| `lyrics-selection.json` | `{videoId: {source,id}}`(최대 500) | 곡별 가사 후보 선택 |
| `session/`, `Network/Cookies` 등 | Chromium 프로필 | YouTube 로그인 쿠키(Chromium 형식, DPAPI로 감싼 키로 암호화) |

이 PC 상태: 설치된 기존판 없음(`%LOCALAPPDATA%\Programs`에 없음), `%APPDATA%\youtube-music\` 없음 → 실데이터 이관 시험은 불가, 합성 복사본으로 시험(`rust-lite/src/data.rs` 테스트).
