# 4. Windows 빌드 검증

환경: Windows 11 Pro 10.0.26300, Ryzen 5 5600X(6코어/12스레드), RAM 48 GB, rustc/cargo 1.100.1 (stable-x86_64-pc-windows-msvc, VS 2022 Build Tools 14.44), WebView2 Runtime 158.0.4370.61.

```
cd rust-lite
cargo build --release      # opt-level="s", lto, codegen-units=1, panic=abort, strip, +crt-static
cargo test --release       # 10 passed (데이터 이관·재생목록·싱크 4, URL·이스케이프 3, 가사 정리·LRC 3, + 무시된 네트워크 시험 1)
cargo test --release -- --ignored net_   # 실제 LRCLIB/Netease 호출 (0.2.0)
```

| 항목 | 결과 |
|---|---|
| release 빌드 | 성공, 경고 0 |
| exe 크기 | **0.2.0: 1,575,424 B**(ureq+SChannel TLS·regex-lite·rfd 추가). 0.1.0: 1,016,320 B (≈0.97 MB, SMTC·CRT 정적 링크 포함. 첫 빌드(SMTC 전, 동적 CRT)는 871,936 B) |
| 의존 DLL (`dumpbin /DEPENDENTS`) | user32, kernel32, comctl32, gdi32, shell32, msimg32, ntdll, oleaut32, combase, ole32, imm32, shlwapi, advapi32, dwmapi, bcryptprimitives, api-ms-win-core-winrt/synch — **모두 OS 기본**. vcruntime140.dll 없음(CRT 정적 링크), WebView2Loader.dll 없음(webview2-com이 로더를 정적으로 포함) |
| 외부 런타임 | Microsoft Edge WebView2 Runtime(Evergreen)만 필요. 없으면 시작 때 안내 창 + 설치 페이지 열기 |
| 기존판 비교 | Electron 설치본 `YouTube-Music-Setup-3.6.0.exe` 88.6 MB(OneDrive 배포 폴더 기준), 설치 후 Electron 런타임 포함 수백 MB |
| 실행 확인 | 창 표시 → www.youtube.com 로드 → 자동 재생, 음악 전용 모드로 `quality: tiny`, Google 로그인 화면(accounts.google.com/v3/signin/identifier)까지 이동 확인 |
| 로그인 | 이 PC에선 하지 않음(주인 결정: 다른 PC에서 포터블 zip으로 시험) |

## 포터블 배포본

`rust-lite/package/make-portable.ps1` → `rust-lite/dist/YouTubeMusicLite-<버전>-<커밋>-win-x64.zip` (YouTubeMusicLite.exe + README.txt).
설치형이 아닌 포터블을 고른 이유: exe 하나·레지스트리 무변경이라 시험 PC를 더럽히지 않고, 지울 때 폴더 두 개(압축 푼 곳, `%LOCALAPPDATA%\YouTubeMusicLite`)만 지우면 된다. 설치형(바로가기·시작 메뉴·자동 업데이트)은 정식 배포 단계에서 검토.
