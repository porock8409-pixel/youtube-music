# 16. 앱 아이콘을 YouTube Music 로고로 (0.3.7)

요청(2026-12-15): 주인이 0.3.6의 보라색 음표 아이콘 대신 쓸 아이콘을 정함 — 기존 Electron 앱과 같은 YouTube Music 로고(빨간 원, 흰 고리, 흰 재생 삼각형). 비공개 개인 빌드, 공개 배포 없음. 후보 비교 작업은 중단되어 후보 파일은 만들지 않았다.

## 1. 원본
- 주인 이미지(512 px, 원 지름 464)를 기준으로 삼음. 저장소의 기존판 `assets/icon_original.png`는 고리가 투명하고 원이 찌그러져 있어 쓰지 않음(기존판 `assets/icon.*`는 건드리지 않음).
- 잰 비율(원 반지름 R 기준, 중심에서): 고리 바깥 0.5905R · 안쪽 0.519R, 삼각형 왼쪽 변 -0.194R, 꼭짓점 +0.315R, 반높이 0.293R(정삼각형).

## 2. 만드는 법 — `rust-lite/assets/make-icon.py`
- 같은 도형 정의로 `app.svg`(256), `app-small.svg`(16 px 도형을 늘린 것), `app.ico`(16·20·24·32·40·48·64·256, PNG 항목), `png/app-<n>.png`(256은 exe 안 예비 아이콘)를 만든다.
- 래스터는 목표 크기의 16배로 그린 뒤 BOX로 줄임(알파 미리 곱함) — LANCZOS의 테두리 번짐이 없다.
- 작은 크기: 16·20 px은 고리 안팎과 삼각형 세로 변을 픽셀 경계에 맞춘 손맞춤(16: 고리 4~5 px, 삼각형 -2~+3 px·반높이 2.75 / 20: 고리 5~6.5 px, 삼각형 -2~+3.6·반높이 3.1). 24 px은 고리 1.3 px, 32~48 px은 1.6 px 이상.
- 쓰는 곳은 0.3.6과 같다(리소스 1번): exe, 메인 창 작은 아이콘·작업 표시줄 단추, 트레이, 미니 막대·가사 창. 코드 변경은 주석뿐.

## 3. 확인
- 크기별(어두운·밝은 바탕, 실제 크기 + 확대) [img/037-icon-sizes.png](img/037-icon-sizes.png)
- exe 리소스를 셸이 꺼낸 그대로(`SHDefExtractIconW`, 16~256) [img/037-icon-exe.png](img/037-icon-exe.png)
- 작업 표시줄(125%, 40 px 항목) [img/037-icon-taskbar.png](img/037-icon-taskbar.png), 트레이 넘침 영역(20 px 항목, 첫 줄 두 번째 — 왼쪽 보라색은 같이 돌던 0.3.6) [img/037-icon-tray.png](img/037-icon-tray.png), 확대 [img/037-icon-tray-taskbar-zoom.png](img/037-icon-tray-taskbar-zoom.png)
- `cargo test --release`: 15 통과, 1 무시.
- 100% 배율(16 px 항목)은 이 PC 설정을 바꾸지 않아 실제 화면으로는 못 봄(미리보기로 확인).

## 4. 남은 점
- 기존 'YouTube Music' 앱과 아이콘이 같아 작업 표시줄에서 아이콘만으로는 구분되지 않음(창 제목으로 구분).

## 5. 배포
`OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.3.7-2e762e7-win-x64.zip` — 820,227 B, SHA-256 `4e8bd81f3d8905566578a2eaef275bc32b6203088f10765facb436a54b90f837`, exe 1,633,280 B. README.txt에 0.3.7 절. 0.1.0~0.3.6 파일, 'YouTube Music' 폴더, 배포 스크립트, 기존 앱 데이터는 건드리지 않음.
