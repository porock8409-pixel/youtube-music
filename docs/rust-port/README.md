# Rust + WebView2 경량 시제품 작업 노트

기준: `windows` 브랜치 v3.7.0 (e7b7c23, Electron). 시제품: `rust-lite/`. 브랜치 `rockuen/rust-webview2-prototype`(origin에 푸시, PR 없음).

| 단계 | 문서 |
|---|---|
| 1. 기능 목록 대조 | [01-feature-matrix.md](01-feature-matrix.md) |
| 2. 설계 검토 | [02-design.md](02-design.md) |
| 3. 시제품 구현 범위 | [03-prototype.md](03-prototype.md) |
| 4. 빌드 검증·포터블 배포본 | [04-build.md](04-build.md) |
| 5. 같은 조건 측정 | [05-measurement.md](05-measurement.md) (원자료 `measure-results/`) |
| 6. 개선 후보 우선순위 | [06-priorities.md](06-priorities.md) |
| 7. 미니 플레이어·가사 이식 (0.2.0) | [07-mini-lyrics.md](07-mini-lyrics.md) |
| 8. 창 띄운 재생 CPU 원인 조사 (0.3.0) | [08-cpu-visible.md](08-cpu-visible.md) |
| 9. 광고 시점 음악 끊김 반복 (0.3.1) | [09-ad-stutter.md](09-ad-stutter.md) |
| 10. 숨김·미니 재생 CPU 더 줄이기 (조사, 적용 없음) | [10-cpu-hidden.md](10-cpu-hidden.md) |
| 11. 광고 건너뛰기 제거 — YouTube 광고 차단 경고 대응 (0.3.2) | [11-no-adskip.md](11-no-adskip.md) |
| 12. 미니 플레이어를 작업 표시줄 위 한 줄 막대로 (0.3.3) | [12-mini-taskbar.md](12-mini-taskbar.md) |
| 13. 숨김·미니 재생 중 광고 뒤 멈춤 대응, 건너뛰기 버튼 누르기 (0.3.4) | [13-ad-stall.md](13-ad-stall.md) |
| 14. 창을 숨기면 광고·곡 넘김에서 멈춤 — 숨긴 채 그리기 유지 (0.3.5) | [14-hidden-render.md](14-hidden-render.md) |
| 15. 시작 메뉴를 닫은 뒤 작업 표시줄이 막대를 덮음, 새 앱 아이콘 (0.3.6) | [15-start-menu.md](15-start-menu.md) |
| 16. 앱 아이콘을 YouTube Music 로고로 (0.3.7, 비공개 빌드) | [16-ytm-icon.md](16-ytm-icon.md) |
| 17. 가사 팝업을 막대에 맞춤, 미니 모드로 시작 (0.3.8) | [17-popup-startmini.md](17-popup-startmini.md) |

요약(17, 0.3.8, 2026-12-15): 가사 팝업이 막대와 같은 너비·양 끝으로 막대 바로 위(겹친 막대면 아래 변 = 작업 표시줄 위 변)에 붙고 막대 끌기를 따라감, 높이 끌어 조절·기억. 0.3.7 팝업은 tao 크기가 375×333 px로 남고 CSS 고정이라 잘렸음. 로그인돼 있으면 메인 창 없이 막대만으로 시작(트레이 '시작할 때 미니 모드', 기본 켬), 시작 그리기 유지로 숨긴 채 첫 곡 재생. CPU 비교는 주인 요청으로 중단, 측정 안 함.

요약(16, 0.3.7, 2026-12-15): 주인 지정으로 앱 아이콘을 기존 Electron 앱과 같은 YouTube Music 로고(빨간 원·흰 고리·흰 재생 삼각형)로 바꿈. 16·20 px은 픽셀 경계 손맞춤. 기능은 0.3.6과 같음. 비공개 개인 빌드.

요약(15, 0.3.6, 2026-12-15): 작업 표시줄에 포커스가 있는 채 시작 메뉴를 Esc로 닫으면 작업 표시줄이 시작 메뉴의 z 띠(band 6)에 남아 보통 창(band 1)은 위로 못 감 — 전경 돌려주기·band 6에서 SetParent 모두 거부됨. 0.3.6은 막대를 늘 Shell_TrayWnd 자식으로 넣고(함께 그려짐), Windows 11 작업 표시줄이 입력을 가져가므로 보이지 않는 감지 창으로 마우스가 오면 막대를 꺼내 입력을 받음. 12가지 경우 ×3 모두 보임(0.3.5는 작업 표시줄 포커스+시작→Esc 3/3 가려짐), 모니터보다 큰 보통 창에서 막대를 숨기던 전체 화면 오판도 고침(셸 판단 = 작업 표시줄 WS_EX_TOPMOST). 숨김+미니 CPU 0.25 vs 0.3.5 0.32%. 새 원본 앱 아이콘(exe 리소스·창·작업 표시줄·트레이).

요약(14, 0.3.5, 2026-12-15): 숨긴 WebView(IsVisible=false)는 rAF·IntersectionObserver·video 프레임 콜백이 0회. 그리기를 끈 빌드는 비로그인에서도 곡 끝에서 멈춤 재현. 0.3.5는 광고 중·본곡이 안 흐르는 동안(곡 끝·곡 넘김·커스텀 큐 이동·다음/이전)만 창은 숨긴 채 IsVisible=true. 숨김+미니 15분 곡 끝 16번·커스텀 큐 10곡 멈춤 0. 숨김+미니 CPU 0.21 vs 0.3.4 0.26%(잡음 안), 그리기 유지 중 약 1%.

요약(13, 0.3.4, 2026-12-15): 숨김 상태에서 사용자가 멈추지 않았는데 멈춰 있으면 playVideo → 3초 그리기 순으로 복구(한 멈춤 3번·10분 8번, seek 없음), YouTube 건너뛰기 버튼이 보이면 0.5~1.5초 뒤 브라우저 입력으로 누름(트레이에서 끔), diag.log에 광고·상태·멈춤 기록. 비로그인 숨김+미니 곡 끝 16번 멈춤 없음, 로그인 계정(신고 조건)은 시험 못 함. 숨김+미니 CPU 0.23 vs 0.3.3 0.18%(잡음 안).

요약(12, 0.3.3, 2026-12-15): 미니 플레이어 기본이 작업 표시줄에 겹친 한 줄 막대(125%에서 450×375 → 425×50 px). 확장 모드·작업 표시줄 바로 위 띄우기는 메뉴로. 숨김+미니 재생 0.20/0.21% vs 0.3.2 0.29/0.32%, Private WS 239/232 vs 272/261 MB(잡음 ±0.05~0.07, PC 부하 높음). 한계: 시작 메뉴를 닫은 뒤 작업 표시줄이 전경으로 남으면 막대를 덮음.

요약(10, 2026-12-14): 숨김+미니 재생 약 0.27~0.34%, 일시정지 약 0.03%(12코어). 분해하면 YouTube 렌더러 0.14 · 브라우저 0.07 · GPU 0.04 · 미니 0.03 · 오디오 0.02 · 앱 본체 0.006. 진행률 1초·점검 간격·광고 이벤트화·Low 끔·GPU 합성 끔·숨김 위장 해제 모두 잡음(±0.05~0.07) 안이거나 나빠져 **적용 없음, 0.4.0 만들지 않음**. 배포 최신은 0.3.2(광고 건너뛰기 제거, [11](11-no-adskip.md)).

요약(0.3.0, 미니 플레이어 포함 같은 기능 비교): 최소화+미니 재생 CPU 0.89(기존판) vs **0.24%**, 메모리 478 vs 261 MB · 일시정지+미니 0.56 vs **0.04%** · 창 띄운 재생 0.90 vs 1.12%(0.2.0의 1.27에서 줄었으나 아직 높음).

요약(0.2.0): 최소화+미니 플레이어 재생 상태에서 CPU 0.74(기존판) vs 0.78%(시제품) — 같은 수준, 메모리(Private WS) 490 vs 257 MB. 일시정지+미니 0.54 vs 0.50%, 425 vs 316 MB. 창 띄운 재생은 여전히 시제품 CPU가 높음(1.27 vs 0.88). exe 약 1.5 MB.

0.1.0 요약(미니 플레이어 없음): 숨기고 듣는 상태에서 CPU 0.90 → 0.22%(12코어 정규화), 메모리(Private WS) 505 → 126 MB. 창을 띄우고 재생할 때 CPU는 시제품이 더 높음(1.22 vs 0.90). exe 약 1 MB(기존 설치본 88.6 MB).

시험용 배포 0.3.8(팝업 막대 맞춤·미니 모드로 시작, [17](17-popup-startmini.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.8-edd6bf3-win-x64.zip` (824,050 B, SHA-256 9ede1bfa8d4aaca4c4ae86ae8449d18c0749c05901c3ba8d2bd6195209e1dab3, exe 1,640,960 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.7(YouTube Music 로고 아이콘, 비공개, [16](16-ytm-icon.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.7-2e762e7-win-x64.zip` (820,227 B, SHA-256 4e8bd81f3d8905566578a2eaef275bc32b6203088f10765facb436a54b90f837, exe 1,633,280 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.6(시작 메뉴 뒤 막대 가림 수정·새 아이콘, [15](15-start-menu.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.6-9b7f31b-win-x64.zip` (846,927 B, SHA-256 45c1b48f83a28f8fcf772306489293e2f7555b1c1b8ed9c43da38ae6cb8e36f7, exe 1,659,904 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.5(숨긴 채 그리기 유지, [14](14-hidden-render.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.5-9ebd458-win-x64.zip` (806,105 B, SHA-256 ef49edfaf5e3a68f397f2f31b0f3251b61c562fbee0f5a59ae5b6597420dd5de, exe 1,616,896 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.4(광고 뒤 멈춤 복구·건너뛰기 버튼, [13](13-ad-stall.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.4-713a01b-win-x64.zip` (803,337 B, SHA-256 6704302106e3ae920aa75a484046167d7701fd22e785164570dafcf5dd137a39, exe 1,611,264 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.3(작업 표시줄 막대 미니 플레이어, [12](12-mini-taskbar.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.3-c3b2655-win-x64.zip` (796,918 B, SHA-256 dd87c72271d643c59d7946cbd5504bd467d6a3b992be334c62be997d52b650f9, exe 1,597,440 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.2(광고 건너뛰기 제거, [11](11-no-adskip.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.2-307a85d-win-x64.zip` (788,159 B, SHA-256 f55a9a1db2b2cf5acefe927ced47eb7b18b67be2282586696a724964c021628e, exe 1,577,984 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.1(광고 끊김 수정만, [09](09-ad-stutter.md)): `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.1-cf789c8-win-x64.zip` (787,707 B, SHA-256 2e6ec853315dde65b4916f9a848743d1ab3cd9566d4c8d879ded5208034e2d7b, exe 1,580,544 B). 이전 파일은 그대로 둠.

시험용 배포 0.3.0: `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.0-ecd340c-win-x64.zip` (785,163 B, SHA-256 564fecdd3be7e9b3552d13919f3094b9fa1042fc189abfd71430184907266ae2, exe 1,575,424 B). 0.1.0·0.2.0 파일은 그대로 둠.

시험용 배포 0.2.0: `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.2.0-7ad0e49-win-x64.zip` (784,891 B, SHA-256 f5364003ba42e120107f4ee912b36e9145d8ecd4805ff9596521f9a2622e351f, exe 1,575,424 B). 0.1.0 파일은 그대로 둠.

시험용 배포 0.1.0: `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.1.0-fc3b73c-win-x64.zip` (528,321 B, SHA-256 b8b948e523d722874ba6be34d59a8a1095b089a764a4e3e0e9e492669e6132c7). 공유 링크 없음.
