# Rust + WebView2 경량 시제품 작업 노트

기준: `windows` 브랜치 v3.7.0 (e7b7c23, Electron). 시제품: `rust-lite/`. 로컬 브랜치 `rockuen/rust-webview2-prototype`(원격 푸시 안 함).

| 단계 | 문서 |
|---|---|
| 1. 기능 목록 대조 | [01-feature-matrix.md](01-feature-matrix.md) |
| 2. 설계 검토 | [02-design.md](02-design.md) |
| 3. 시제품 구현 범위 | [03-prototype.md](03-prototype.md) |
| 4. 빌드 검증·포터블 배포본 | [04-build.md](04-build.md) |
| 5. 같은 조건 측정 | [05-measurement.md](05-measurement.md) (원자료 `measure-results/`) |
| 6. 개선 후보 우선순위 | [06-priorities.md](06-priorities.md) |

요약: 숨기고 듣는 상태에서 CPU 0.90 → 0.22%(12코어 정규화), 메모리(Private WS) 505 → 126 MB. 창을 띄우고 재생할 때 CPU는 시제품이 더 높음(1.22 vs 0.90). exe 약 1 MB(기존 설치본 88.6 MB).

시험용 배포: `OneDrive\Developed Apps\YouTubeMusicLite-시제품\YouTubeMusicLite-0.1.0-fc3b73c-win-x64.zip` (528,321 B, SHA-256 b8b948e523d722874ba6be34d59a8a1095b089a764a4e3e0e9e492669e6132c7). 공유 링크 없음.
