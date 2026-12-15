# 11. 광고 건너뛰기 제거 (0.3.2)

신고(2026-12-15, 주인): 0.3.1에서 YouTube가 "광고 차단 프로그램은 YouTube 서비스 약관을 위반합니다 … 사용 중지하지 않으면 동영상 재생이 차단됩니다" 경고 화면을 띄움.
결정(주인): 광고 건너뛰기 모듈을 없앤다. 광고는 그대로 재생되어도 된다.

## 1. 제거한 것

| 위치 | 내용 | 비고 |
|---|---|---|
| `inject.js` `skipAds()` | 광고 판정(`#movie_player.ad-showing/.ad-interrupting`), 광고 영상 끝으로 보내기(`currentTime = duration`), 건너뛰기 버튼 `click()`, 광고당 1회·1분 3회 제한, `ad` 메시지 | 경고의 직접 원인으로 가장 유력 |
| `inject.js` `ended` 처리 | "광고 중 ended 무시"(광고 판정) | 플레이어 상태 `checkQueueEnd()`로 대체(아래 3) |
| `inject.js` `applyVideoQuality`, `reportPosition` | 광고 중이면 건너뜀(`.ad-showing` 검사) | 화질은 새 미디어마다 시도 횟수 초기화, 위치는 플레이어 API `getCurrentTime()`(광고 중 본곡 기준 0) |
| `inject.js` 진단 | `ad-start/ad-end/ad-seek/ad-click/ad-noseek/ad-seek-paused/ended-during-ad`, 각 줄의 `ad` 값 | 남긴 것: `pause/playing/waiting/stalled/emptied/error/seek-back`, 커스텀 큐 `queue-end` |
| `inject.js` AV1 차단 | `MediaSource.isTypeSupported`·`HTMLMediaElement.prototype.canPlayType` 덮어쓰기 (음악 전용 모드 끈 때, 또는 `YTLITE_BLOCK_AV1=1`) | 아래 2 |
| `inject.js` `start()` | `history.pushState/replaceState` 덮어쓰기 | `yt-navigate-finish`·`popstate` 이벤트 청취로 대체(2초 주기 점검은 그대로) |
| `main.rs` | `App.ad`, `"ad"` 메시지 처리, 미니 플레이어로 보내던 `adShowing`, `YTLITE_BLOCK_AV1`·`__BLOCK_AV1__` | 미니 플레이어 HTML(기존판 그대로)의 '광고 대기중' 표시는 값이 없어 늘 숨김 |
| README·메뉴 | 광고 자동 스킵 문구 | 트레이 메뉴·설정에는 광고 항목이 원래 없었음 |

광고를 가리는 CSS 주입, 네트워크 요청 차단(`WebResourceRequested` 필터 등)은 원래 없었다(확인: `rust-lite/src` 전체 검색).

## 2. AV1 차단을 뺀 근거
- 페이지 내장 함수(코덱 판별)를 덮어쓰는 것은 YouTube 스크립트가 볼 수 있는 "브라우저와 다른 동작"이다. 광고 차단 판정에 쓰이는지는 알 수 없으나 경고 원인 후보에서 지우는 비용이 작다.
- 0.3.1 기본값은 "음악 전용 모드를 끈 때만"이라 대부분 사용자(기본 ON)에겐 원래 꺼져 있었다. 효과는 창을 띄우고 영상까지 볼 때 CPU 약 0.1%p([08](08-cpu-visible.md))뿐이고 숨김·미니 재생엔 영향 없음.
- 그래서 코드째 제거. 필요하면 git 이력(cf789c8)에서 되살릴 수 있다.

## 3. 남긴 주입과 이유

| 주입 | 이유 | 광고 차단으로 보일 위험 |
|---|---|---|
| `document.hidden`/`visibilityState`를 load 이후 `false`/`'visible'`로 위장 | 숨김(트레이)·미니 상태 재생 유지와 곡 넘김 — 기존 Electron 판과 같은 방식. [10](10-cpu-hidden.md)의 위장 해제 실험에서 한 번은 넘김이 됐지만 1회 시험이라 유지 | 낮음(광고와 무관한 페이지 상태, 백그라운드 재생 확장들이 흔히 씀) |
| 2초마다 상태 읽기: 메타데이터·재생목록 위치·재생 위치 | 트레이·SMTC·재생 복원 | 읽기만 함 |
| 음악 전용 모드: 플레이어 API `setPlaybackQualityRange(최저)` | 기존판 기능(기본 ON) | 낮음(YouTube 화질 메뉴와 같은 공개 API) |
| 자동재생 토글 클릭(커스텀 큐면 끔, 아니면 켬) | 기존판 기능 | 낮음(사용자 UI 조작과 같음) |
| `video` 이벤트 청취(play/pause/ended/volumechange/timeupdate 등) | 상태 표시, 커스텀 큐 다음 곡 | 읽기만 함 |
| 호스트 명령(`__ytl.cmd`): 재생/일시정지/이전/다음/볼륨/이동 | 트레이·미디어 키·미니 플레이어 | 사용자 조작일 때만 |
| 가사 팝업 서비스(`services.js`): 검색·라이브러리 탭에서 같은 출처 `/youtubei/v1/search·browse`, 페이지 HTML 요청 | 기존판 기능 | 사용자가 탭을 쓸 때만, 광고와 무관 |
| 브라우저 인자 `--autoplay-policy=no-user-gesture-required`, `--disable-features=…HardwareMediaKeyHandling` | 시작 시 자동 재생, 미디어 키를 앱 SMTC로 받기 | 페이지에서 보이지 않음 |

커스텀 큐 다음 곡(`checkQueueEnd()`): 광고 판정 없이 **플레이어 상태가 `0`(끝남)이면 그 곡마다 한 번** 다음 곡으로 넘긴다. video `ended` 1.5초 뒤와 2초 주기 점검에서 부른다.
- 광고 중 플레이어 상태는 `-1`이라(확인 기록 `ps`) 광고 끝을 곡 끝으로 보지 않는다.
- 2초 주기 점검을 넣은 이유: 곡 끝에 광고(후행 광고)가 붙으면 본곡 `video`가 비워지고 광고 영상으로 바뀌어 본곡의 `ended`가 나지 않았다(`cq.diag.log`: 곡 끝 직후 길이 1234초짜리 광고 시작). 0.3.1까지는 광고를 건너뛰어 드러나지 않던 경우.

## 4. 확인 (이 PC, 비로그인 스크래치 프로필, 0.3.2 릴리스 빌드)
`scripts/measure/noad-check.sh` — 앱 실행 → 4초 뒤 최소화(숨김+미니) → `adwatch.mjs` 0.25초 기록 + 15초마다 경고 화면 검사(`ytd-enforcement-message-view-model` 요소, 본문 "광고 차단/ad blocker" 문자열). 원자료 `measure-results/no-adskip/`.

| 시험 | 결과 | 원자료 |
|---|---|---|
| 창 표시 → 4초 뒤 숨김+미니, JGwWNGJdvx8 150초 | 시작 광고 104초를 끝까지 재생 → 7초 무음(YouTube) → 다음 광고 83초 재생 시작. 건너뛰기·끝으로 보내기 없음 | `JGwWNGJdvx8.*` |
| 같은 조건, kJQP7kiw5Fk 150초 | 광고 28.5초 재생 → 다음 광고 179.5초 재생 | `kJQP7kiw5Fk.*` |
| 같은 조건, kJQP7kiw5Fk 약 9분 | 광고 176초 + 254초(2개 묶음)를 숨김 상태로 끝까지 재생 → **본곡 0초부터 재생**(444초 시점). 광고 중 플레이어 API 위치 0(재생 복원에 광고 위치가 저장되지 않음) | `long.*` |
| 숨김 상태 곡 끝(끝 6초 전으로 이동) | 곡 끝 → 후행 광고 45초 재생 → YouTube 자동재생으로 **다음 곡 전환**(490Jpumja2c) | `long.*` |
| 미디어 키 재생/일시정지(숨김, 광고 중) | 멈춤 → 다시 재생 정상 | 작업 기록 |
| 미디어 키 이전(숨김) | 최근 재생의 앞 곡으로 이동 정상 | `long.diag.log` |
| 미디어 키 다음(숨김), 0.3.2 3회 | 1회째 3초 만에 다음 곡. 2·3회째는 곡 끝으로 간 뒤 멈춤(다음 곡 안 감) | `v032-next.next.log` |
| 같은 시험, **0.3.1** 3회 | 똑같이 1회째만 넘어가고 2·3회째 멈춤 → **0.3.2 회귀 아님**(기존 문제, 아래 5) | `v031-next.next.log` |
| 커스텀 큐(재생목록 2곡, 숨김+미니, 미니에서 재생 시작) | 시작 광고 15초 끝 → 곡 넘김 없음(오작동 없음). 곡 끝 → `queue-end` 1번 → **4초 안에 재생목록 다음 곡**(JGwWNGJdvx8). YouTube 자동재생 토글 꺼짐 확인 | `cq2.*` |
| 경고 화면 검사(15초 간격, 위 150초 시험 2회 + 각 시험 중간) | `ytd-enforcement-message-view-model` 없음, "광고 차단/ad blocker" 문구 없음 | `*.session.log` |
| `cargo test` | 9 통과, 1 무시(기존과 같음) | |

참고: 이 PC 비로그인에서는 YouTube가 광고 건너뛰기 버튼을 보여 주지만(`skip:true`) 앱은 누르지 않는다. 사용자가 직접 누르는 것은 그대로 된다.

## 5. 한계·남은 위험
- 경고는 로그인 계정에서 떴는데 여기서는 비로그인으로만 시험했다. 이 PC에서는 0.3.1에서도 경고를 보지 못했으므로 "0.3.2에서 경고가 안 뜸"은 원인 제거의 증거가 아니라 회귀 없음의 확인이다.
- YouTube가 경고를 계정·쿠키에 얼마나 기억하는지 모른다. 이미 경고가 뜬 프로필은 몇 번 더 보일 수 있다(README 대처 안내).
- visibility 위장은 남아 있다. YouTube가 이것까지 문제 삼으면 다음 후보.
- 광고가 길다(이번 시험 15초~4분, 2개 묶음, 곡 끝 후행 광고 포함). 본곡 시작이 그만큼 늦다 — 주인 결정대로 감수.
- **기존 문제(0.3.1도 같음)**: 숨김 상태에서 미디어 키 '다음'은 YouTube 다음 버튼이 안 보여 '곡 끝으로 이동'으로 대신하는데, 곡이 바뀐 뒤 두 번째부터는 곡 끝에서 멈추고 다음 곡으로 안 넘어갈 때가 있다(시험 3회 중 2회, 두 버전 같음). 커스텀 큐 재생 중에는 호스트가 다음 곡을 직접 틀어 해당 없음. 이번 범위(광고 제거)가 아니라 고치지 않았다 — 다음 후보: 큐가 아닐 때 '다음'을 YouTube 다음 영상 주소로 직접 이동.
- 숨김 상태 곡 넘김은 YouTube 자동재생과 후행 광고에 기대므로, 로그인 계정에서 광고 형태가 다르면 결과가 다를 수 있다.

## 6. 배포
`OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.2-307a85d-win-x64.zip` — 788,159 B, SHA-256 `f55a9a1db2b2cf5acefe927ced47eb7b18b67be2282586696a724964c021628e`, exe 1,577,984 B(`--version` → 0.3.2). 0.1.0~0.3.1 파일, 'YouTube Music' 폴더, 배포 스크립트는 건드리지 않음.
