//! 작업 표시줄에 겹친 미니 플레이어 막대를 지킨다 — 주기 타이머 없이 이벤트로만.
//! - 작업 표시줄을 누르면 작업 표시줄이 맨 위로 올라와 막대를 가린다 → 전경 창이 바뀔 때(EVENT_SYSTEM_FOREGROUND) HWND_TOPMOST를 다시 건다.
//! - 전체 화면 앱이 앞에 있으면 막대를 숨기고, 벗어나면 다시 보인다. 판정은 셸과 같게: 전경 창이 모니터를 덮고 **작업 표시줄이 항상 위를 잃었을 때**
//!   (셸은 전체 화면 앱이 앞에 오면 Shell_TrayWnd의 WS_EX_TOPMOST를 뗀다). 0.3.5까지는 모니터를 덮는지만 봐서, 모니터보다 크게 그려지는
//!   보통 창(예: 자체 제목 표시줄 앱의 '최대화', 0.3.6 시험의 [-9,-9,1929,1089] 창)에서도 막대를 숨겼다.
//! - 작업 표시줄 자동 숨김이면 작업 표시줄 창이 움직일 때(EVENT_OBJECT_LOCATIONCHANGE, explorer 프로세스만) 보이는지 보고 따라 숨기고 보인다.
//!   이 훅은 자동 숨김일 때만 건다(마우스 움직임마다 불리는 이벤트라서).
//!
//! 시작 메뉴 (0.3.6): 시작 메뉴가 열리면 explorer가 작업 표시줄을 보통 창 띠(z band 1, ZBID_DESKTOP)에서 시작 메뉴의 띠
//! (band 6, ZBID_IMMERSIVE_MOGO)로 올린다. 시작 메뉴를 Esc로 닫았는데 전경이 작업 표시줄에 남으면 작업 표시줄이 band 6에 그대로 머문다.
//! 보통 앱 창은 band 1에만 있을 수 있어 HWND_TOPMOST·NOTOPMOST→TOPMOST·숨겼다 보이기로는 그 위로 못 간다. 다른 앱으로 전경을 돌려주는
//! 것도(SetForegroundWindow, AttachThreadInput, UI Automation SetFocus) 이 프로세스에서는 거부된다(0.3.6 시험, Windows 11 26300).
//! 작업 표시줄이 band 6에 있을 때는 그 자식으로 넣는 것(SetParent)도 ERROR_INVALID_PARAMETER로 실패한다(띠가 다른 창끼리는 부모·자식이 못 됨).
//! 그래서 0.3.6은 **작업 표시줄에 겹친 동안 막대를 늘 Shell_TrayWnd의 자식 창으로 둔다**(TrafficMonitor와 같은 방식). 자식은 작업 표시줄과
//! 같이 그려지므로 band가 바뀌어도, 전체 화면 앱이 작업 표시줄을 덮어도, 자동 숨김으로 작업 표시줄이 들어가도 그대로 따라간다.
//! 0.3.3이 이 방식을 피한 이유는 남는 위험으로 받아들인다: 입력 큐가 explorer 작업 표시줄 스레드와 묶이고(explorer가 멈추면 우리 창 입력도 멈춤),
//! explorer가 다시 시작하면 막대 창이 함께 없어진다 → main.rs가 WindowEvent::Destroyed를 받아 3초 뒤 막대를 다시 만든다.
//! 넣기에 실패하면(작업 표시줄 없음, band 1이 아님) 0.3.5처럼 소유자 없는 항상 위 창으로 두고, 다음 전경 바뀜 때 다시 넣어 본다.
//! 입력: Windows 11 작업 표시줄은 XAML 섬이 자기 영역의 마우스 입력을 모두 가져가서, 자식으로 넣은 막대(WebView2)는 보이기만 하고
//! 클릭·마우스 올림을 하나도 못 받는다(0.3.6 시험: 페이지에 pointer 이벤트 0개, 누르면 작업 표시줄이 전경이 됨).
//! 그래서 막대 자리에 **보이지 않는 감지 창**(투명도 1/255, 항상 위, WS_EX_NOACTIVATE, 0.3.5 막대와 같은 방식으로 관리)을 둔다.
//! 마우스가 감지 창에 들어오면 막대를 꺼내(소유자 없는 항상 위 창 = 0.3.5와 같은 상태) 클릭·끌기·휠·우클릭을 그대로 받고,
//! 커서가 막대 밖으로 나가면(0.3초 간격 일회성 확인 — 마우스가 막대 위에 있는 동안만) 다시 넣는다.
//! 남는 한계: 작업 표시줄이 band 6에 머문 동안은 감지 창도 그 아래라, 막대는 보이지만 누르면 작업 표시줄로 간다(다른 창을 누르면 풀림).
//!
//! 작업 표시줄을 소유자로 삼는 방법(소유된 창은 소유자 위)은 다른 프로세스 창이라 SetWindowLongPtr(GWLP_HWNDPARENT)가 무시된다(0.3.3).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::core::BOOL;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MapWindowPoints, MonitorFromWindow};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, FindWindowW, GA_PARENT, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetDesktopWindow,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_TOP, HWND_TOPMOST, IsWindow, IsWindowVisible, KillTimer,
    OBJID_WINDOW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SetParent, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WINEVENT_OUTOFCONTEXT, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, MA_NOACTIVATE, WM_MOUSEACTIVATE, CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, IDC_ARROW, LWA_ALPHA, LoadCursorW,
    RegisterClassW, SWP_SHOWWINDOW, SetLayeredWindowAttributes, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WNDCLASSW,
    WS_EX_LAYERED,
};
use windows::core::{s, w};

static MINI: AtomicIsize = AtomicIsize::new(0);
static TRAY: AtomicIsize = AtomicIsize::new(0);
static OVERLAY: AtomicBool = AtomicBool::new(false);
static HIDDEN_FULLSCREEN: AtomicBool = AtomicBool::new(false);
static HIDDEN_AUTOHIDE: AtomicBool = AtomicBool::new(false);
/// 막대가 지금 Shell_TrayWnd의 자식으로 들어가 있음
static DOCKED: AtomicBool = AtomicBool::new(false);
/// 마지막으로 본 작업 표시줄 band (로그용, 바뀔 때만 적음)
static LAST_BAND: AtomicU32 = AtomicU32::new(1);
static HOOKS: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// 막대 자리의 보이지 않는 감지 창 (작업 표시줄 안에 넣었을 때 마우스를 받아 막대를 꺼냄)
static SENSOR: AtomicIsize = AtomicIsize::new(0);
/// 마우스가 막대 위라 꺼내 둔 상태 (나가면 다시 넣음)
static HOVER: AtomicBool = AtomicBool::new(false);
static LOG_DIR: OnceLock<PathBuf> = OnceLock::new();
/// 시험용 YTLITE_NO_TRAY_DOCK: 자식 창 넣기를 끔(0.3.5처럼 동작) — 전후 비교용
static NO_DOCK: OnceLock<bool> = OnceLock::new();

/// 진단 로그(diag.log)를 쓸 폴더. 막대 넣기·빼기, 전체 화면 숨김처럼 드문 일만 적는다
pub fn set_log_dir(dir: PathBuf) {
    let _ = LOG_DIR.set(dir);
}

fn log(line: &str) {
    if let Some(d) = LOG_DIR.get() {
        crate::data::diag_append(d, &format!("overlay {line}"));
    }
}

/// 미니 플레이어 창을 도구 창(작업 표시줄 단추 없음)·비활성 창으로 바꾼다
pub fn set_tool_style(hwnd: isize) {
    unsafe {
        let h = HWND(hwnd as _);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let ex = (ex | (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex);
    }
}

/// 미니 플레이어가 생기거나 모드가 바뀔 때 부른다. overlay: 작업 표시줄에 겹쳐 있음, auto_hide: 작업 표시줄 자동 숨김
pub fn watch(mini: isize, overlay: bool, auto_hide: bool) {
    stop();
    MINI.store(mini, Ordering::Relaxed);
    OVERLAY.store(overlay, Ordering::Relaxed);
    HIDDEN_FULLSCREEN.store(false, Ordering::Relaxed);
    HIDDEN_AUTOHIDE.store(false, Ordering::Relaxed);
    let tray = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.map(|h| h.0 as isize).unwrap_or(0);
    TRAY.store(tray, Ordering::Relaxed);
    let mut hooks = HOOKS.lock().unwrap();
    unsafe {
        let h = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        if !h.is_invalid() {
            hooks.push(h.0 as isize);
        }
        if overlay && auto_hide && tray != 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(HWND(tray as _), Some(&mut pid));
            let h = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_event), pid, 0, WINEVENT_OUTOFCONTEXT);
            if !h.is_invalid() {
                hooks.push(h.0 as isize);
            }
        }
    }
    drop(hooks);
    if overlay && !no_dock() {
        create_sensor();
    }
    check_soon();
    if overlay && auto_hide {
        check_autohide();
    }
}

/// 감시를 멈추고, 작업 표시줄 안에 넣어 둔 막대는 원래(소유자 없는 항상 위 창)로 뺀다.
/// 막대의 자리·크기를 바꾸기 전(모드 전환)과 막대를 닫기 전에 부른다
pub fn stop() {
    HOVER.store(false, Ordering::Relaxed);
    undock("stop");
    destroy_sensor();
    MINI.store(0, Ordering::Relaxed);
    for h in HOOKS.lock().unwrap().drain(..) {
        unsafe {
            let _ = UnhookWinEvent(HWINEVENTHOOK(h as _));
        }
    }
}

/// 막대 창이 (explorer 재시작 등으로) 우리 모르게 없어졌을 때: 상태만 비운다
pub fn forget() {
    DOCKED.store(false, Ordering::Relaxed);
    stop();
}

pub fn is_docked() -> bool {
    DOCKED.load(Ordering::Relaxed)
}

fn mini() -> Option<HWND> {
    match MINI.load(Ordering::Relaxed) {
        0 => None,
        h => Some(HWND(h as _)),
    }
}

fn tray() -> Option<HWND> {
    match TRAY.load(Ordering::Relaxed) {
        0 => None,
        h => Some(HWND(h as _)),
    }
}

/// 전경이 바뀐 직후 한 번 + 0.15·0.4·0.9초 뒤 한 번씩 더 본다. 작업 표시줄의 band·항상 위 상태는 전경 바뀜보다 조금 늦게 바뀌기도 한다
/// (일회성 스레드 타이머 — 불린 뒤 바로 지움, 주기 타이머 아님)
fn check_soon() {
    check();
    unsafe {
        for ms in [150, 400, 900] {
            let _ = SetTimer(None, 0, ms, Some(on_timer));
        }
    }
}

unsafe extern "system" fn on_timer(_h: HWND, _msg: u32, id: usize, _t: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    check();
}

/// 한 번 보기: (넣지 못했으면) 작업 표시줄 안에 넣어 보기 → 넣었으면 끝(작업 표시줄이 알아서 그림) →
/// 아니면 0.3.5처럼 전체 화면 숨김 → 보임 상태 → 맨 위로
fn check() {
    let Some(m) = mini() else { return };
    if !unsafe { IsWindow(Some(m)) }.as_bool() {
        return;
    }
    let fg = unsafe { GetForegroundWindow() };
    let fs = is_fullscreen(fg);
    if debug() {
        let r = rect(fg);
        log(&format!("check fg={} [{},{},{},{}] fullscreen={fs} docked={} hover={}", class_name(fg), r.left, r.top, r.right, r.bottom, DOCKED.load(Ordering::Relaxed), HOVER.load(Ordering::Relaxed)));
    }
    HIDDEN_FULLSCREEN.store(fs, Ordering::Relaxed);
    if OVERLAY.load(Ordering::Relaxed) && !DOCKED.load(Ordering::Relaxed) && !HOVER.load(Ordering::Relaxed) && !no_dock() {
        dock();
    }
    apply_visibility();
    raise();
}

/// 전체 화면·자동 숨김·작업 표시줄 위로 올리기를 맡는 맨 위 창: 넣어 둔 동안은 감지 창, 아니면 막대
fn top() -> Option<HWND> {
    if DOCKED.load(Ordering::Relaxed) { sensor() } else { mini() }
}

fn sensor() -> Option<HWND> {
    match SENSOR.load(Ordering::Relaxed) {
        0 => None,
        h => Some(HWND(h as _)),
    }
}

/// 시험용 YTLITE_OVERLAY_DEBUG: 매 확인을 diag.log에 적음
fn debug() -> bool {
    static D: OnceLock<bool> = OnceLock::new();
    *D.get_or_init(|| std::env::var_os("YTLITE_OVERLAY_DEBUG").is_some())
}

fn no_dock() -> bool {
    *NO_DOCK.get_or_init(|| std::env::var_os("YTLITE_NO_TRAY_DOCK").is_some())
}

fn raise() {
    if let Some(m) = top() {
        unsafe {
            let _ = SetWindowPos(m, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}

/// user32의 GetWindowBand (문서에 없는 함수, Windows 8부터 있음). 없으면 None → 넣기 안 함(0.3.5와 같은 동작)
fn window_band(h: HWND) -> Option<u32> {
    type F = unsafe extern "system" fn(HWND, *mut u32) -> BOOL;
    static FUNC: OnceLock<Option<F>> = OnceLock::new();
    let f = (*FUNC.get_or_init(|| unsafe {
        let m = GetModuleHandleW(w!("user32.dll")).ok()?;
        GetProcAddress(m, s!("GetWindowBand")).map(|p| std::mem::transmute::<_, F>(p))
    }))?;
    let mut band = 0u32;
    unsafe { f(h, &mut band) }.as_bool().then_some(band)
}

/// 막대를 작업 표시줄의 자식으로 넣는다 (화면 자리 그대로)
fn dock() {
    if DOCKED.load(Ordering::Relaxed) {
        return;
    }
    let Some(m) = mini() else { return };
    // explorer가 다시 시작했으면 작업 표시줄 창 핸들이 바뀐다
    if !tray().is_some_and(|t| unsafe { IsWindow(Some(t)) }.as_bool()) {
        let t = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.map(|h| h.0 as isize).unwrap_or(0);
        TRAY.store(t, Ordering::Relaxed);
    }
    let Some(t) = tray() else { return };
    // band 1이 아니면(시작 메뉴가 열려 있는 등) SetParent가 실패한다 → 다음 전경 바뀜 때 다시
    let band = window_band(t).unwrap_or(1);
    if band != 1 {
        if LAST_BAND.swap(band, Ordering::Relaxed) != band {
            log(&format!("dock waits: taskbar band={band}"));
        }
        return;
    }
    LAST_BAND.store(1, Ordering::Relaxed);
    unsafe {
        let r = rect(m);
        let mut p = [POINT { x: r.left, y: r.top }];
        MapWindowPoints(None, Some(t), &mut p);
        let st = GetWindowLongPtrW(m, GWL_STYLE);
        SetWindowLongPtrW(m, GWL_STYLE, (st & !(WS_POPUP.0 as isize)) | WS_CHILD.0 as isize);
        // 소유자 없는 창의 '앞 부모'는 NULL로 돌아올 수 있어 SetParent의 반환값 대신 실제 부모로 판단한다
        let r0 = SetParent(m, Some(t));
        if GetAncestor(m, GA_PARENT) != t {
            SetWindowLongPtrW(m, GWL_STYLE, st);
            log(&format!("dock failed (SetParent {:?})", r0.err().map(|e| e.code())));
            return;
        }
        DOCKED.store(true, Ordering::Relaxed);
        let _ = SetWindowPos(m, Some(HWND_TOP), p[0].x, p[0].y, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW);
        let _ = SetWindowSubclass(m, Some(no_activate_proc), SUBCLASS_ID, 0);
        // 감지 창을 막대 자리(화면 좌표)에 — 끌어서 옮긴 뒤에도 맞게 넣을 때마다 다시 맞춘다
        if let Some(sn) = sensor() {
            let _ = SetWindowPos(sn, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
    log("dock into taskbar");
}

/// 작업 표시줄 안에 넣었던 막대를 다시 소유자 없는 항상 위 창으로 (화면 자리 그대로)
fn undock(why: &str) {
    if !DOCKED.swap(false, Ordering::Relaxed) {
        return;
    }
    let Some(m) = mini() else { return };
    unsafe {
        if !IsWindow(Some(m)).as_bool() {
            return;
        }
        let _ = RemoveWindowSubclass(m, Some(no_activate_proc), SUBCLASS_ID);
        let r = rect(m);
        let _ = SetParent(m, None);
        let st = GetWindowLongPtrW(m, GWL_STYLE);
        SetWindowLongPtrW(m, GWL_STYLE, (st & !(WS_CHILD.0 as isize)) | WS_POPUP.0 as isize);
        let _ = SetWindowPos(m, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        if let Some(sn) = sensor() {
            let _ = ShowWindow(sn, SW_HIDE);
        }
    }
    apply_visibility();
    if why != "hover" {
        log(&format!("undock ({why})"));
    }
}

fn create_sensor() {
    destroy_sensor();
    unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        static REG: OnceLock<()> = OnceLock::new();
        REG.get_or_init(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(sensor_proc),
                hInstance: inst.into(),
                lpszClassName: w!("YTLiteBarSensor"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
        });
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        if let Ok(h) = CreateWindowExW(ex, w!("YTLiteBarSensor"), w!("YTLite bar sensor"), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst.into()), None) {
            // 투명도 1/255: 눈에 안 보이지만 마우스는 받는다(0이면 마우스가 통과)
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA);
            SENSOR.store(h.0 as isize, Ordering::Relaxed);
        }
    }
}

fn destroy_sensor() {
    let h = SENSOR.swap(0, Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = DestroyWindow(HWND(h as _));
        }
    }
}

/// 감지 창: 마우스가 들어오면 막대를 꺼내 그 위에 올린다. 이후 입력은 막대(WebView)가 직접 받는다
unsafe extern "system" fn sensor_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL => {
            // 셸이 작업 표시줄을 내렸으면(전체 화면 앱이 위) 막대도 그 아래 가려져 있다 → 꺼내지 않고 감지 창을 숨긴다.
            // 전경 바뀜 이벤트를 못 받은 경우의 안전장치(0.3.6 시험: 전체 화면 창이 이벤트 없이 전경이 된 일). 다음 전경 바뀜 때 다시 판단
            if taskbar_lowered() {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
                log("hide sensor (taskbar lowered, seen on hover)");
                return LRESULT(0);
            }
            if DOCKED.load(Ordering::Relaxed) && !HOVER.swap(true, Ordering::Relaxed) {
                undock("hover");
                raise();
                unsafe {
                    let _ = SetTimer(None, 0, 300, Some(on_hover_timer));
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

/// 마우스가 막대 위에 있는 동안만 0.3초마다(일회성 타이머를 이어 걸기) 커서가 나갔는지 본다 → 나갔으면 다시 넣기
unsafe extern "system" fn on_hover_timer(_h: HWND, _msg: u32, id: usize, _t: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    if !HOVER.load(Ordering::Relaxed) {
        return;
    }
    let Some(m) = mini() else {
        HOVER.store(false, Ordering::Relaxed);
        return;
    };
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    let r = rect(m);
    // 눌러 끄는 중(왼쪽 단추)이면 밖이어도 기다린다
    let pressed = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000 != 0;
    let inside = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
    if inside || pressed {
        unsafe {
            let _ = SetTimer(None, 0, 300, Some(on_hover_timer));
        }
        return;
    }
    HOVER.store(false, Ordering::Relaxed);
    check();
    if !DOCKED.load(Ordering::Relaxed) {
        // 지금은 못 넣음(작업 표시줄이 band 1이 아님 등) — 다음 전경 바뀜 때 다시
        log("redock deferred");
    }
}

const SUBCLASS_ID: usize = 0x5954_4c36; // "YTL6"

/// 작업 표시줄 안에 넣은 막대: 눌러도 부모(작업 표시줄)를 활성화하지 않는다 → 전경 창이 그대로
unsafe extern "system" fn no_activate_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// 막대 창 좌표 변환: 화면 좌표 → SetWindowPos에 넣을 좌표(작업 표시줄 안에 넣어 둔 동안은 부모 기준)
pub fn to_window_coords(hwnd: isize, x: i32, y: i32) -> (i32, i32) {
    let h = HWND(hwnd as _);
    unsafe {
        let parent = GetAncestor(h, GA_PARENT);
        if parent.0.is_null() || parent == GetDesktopWindow() {
            return (x, y);
        }
        let mut p = [POINT { x, y }];
        MapWindowPoints(None, Some(parent), &mut p);
        (p[0].x, p[0].y)
    }
}

fn apply_visibility() {
    let Some(m) = top() else { return };
    let hide = HIDDEN_FULLSCREEN.load(Ordering::Relaxed) || HIDDEN_AUTOHIDE.load(Ordering::Relaxed);
    unsafe {
        let vis = IsWindowVisible(m).as_bool();
        if hide && vis {
            let _ = ShowWindow(m, SW_HIDE);
            let what = if DOCKED.load(Ordering::Relaxed) { "sensor" } else { "bar" };
            log(&format!("hide {what} (fullscreen={} autohide={})", HIDDEN_FULLSCREEN.load(Ordering::Relaxed), HIDDEN_AUTOHIDE.load(Ordering::Relaxed)));
        } else if !hide && !vis {
            let _ = ShowWindow(m, SW_SHOWNOACTIVATE);
            log(if DOCKED.load(Ordering::Relaxed) { "show sensor" } else { "show bar" });
        }
    }
}

fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

fn monitor_rect(h: HWND) -> RECT {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
    }
    mi.rcMonitor
}

fn class_name(h: HWND) -> String {
    if h.0.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// 전경 창이 전체 화면 앱인가: 모니터 전체를 덮고(바탕 화면·작업 표시줄 제외) + 셸도 그렇게 봐서 작업 표시줄의 항상 위를 뗐을 때.
/// 작업 표시줄 창을 못 찾으면 모니터를 덮는지만 본다(0.3.5까지와 같음)
fn is_fullscreen(fg: HWND) -> bool {
    if fg.0.is_null() {
        return false;
    }
    if matches!(class_name(fg).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return false;
    }
    let (r, m) = (rect(fg), monitor_rect(fg));
    let covers = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
    fullscreen_rule(covers, || covers_taskbar(fg))
}

/// 전체 화면 규칙: 모니터를 덮고, 셸도 작업 표시줄을 내렸어야(lowered) 전체 화면
fn fullscreen_rule(covers_monitor: bool, taskbar_lowered: impl FnOnce() -> bool) -> bool {
    covers_monitor && taskbar_lowered()
}

/// 셸이 전경 창을 전체 화면으로 봐서 작업 표시줄을 아래로 내렸는가 (그 모니터의 작업 표시줄이 막대가 있는 작업 표시줄일 때)
fn covers_taskbar(fg: HWND) -> bool {
    let Some(t) = tray() else { return true };
    unsafe {
        if !IsWindow(Some(t)).as_bool() {
            return true;
        }
        if MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) != MonitorFromWindow(t, MONITOR_DEFAULTTONEAREST) {
            // 다른 모니터의 전체 화면 — 막대가 있는 작업 표시줄은 그대로 보인다
            return false;
        }
        GetWindowLongPtrW(t, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize == 0
    }
}

/// 작업 표시줄이 항상 위를 잃었나(셸이 전체 화면 앱 아래로 내림)
fn taskbar_lowered() -> bool {
    tray().is_some_and(|t| unsafe { IsWindow(Some(t)).as_bool() && GetWindowLongPtrW(t, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize == 0 })
}

/// 자동 숨김 작업 표시줄이 지금 화면에 나와 있는가 (모니터 안에 두께의 절반 넘게 들어와 있으면 나온 것)
fn check_autohide() {
    let Some(h) = tray() else { return };
    let (r, m) = (rect(h), monitor_rect(h));
    let vis_w = (r.right.min(m.right) - r.left.max(m.left)).max(0);
    let vis_h = (r.bottom.min(m.bottom) - r.top.max(m.top)).max(0);
    let thick = (r.right - r.left).min(r.bottom - r.top).max(1);
    let shown = vis_w.min(vis_h) * 2 > thick;
    HIDDEN_AUTOHIDE.store(!shown, Ordering::Relaxed);
    apply_visibility();
}

unsafe extern "system" fn on_event(_hook: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, _id_child: i32, _thread: u32, _time: u32) {
    if mini().is_none() {
        return;
    }
    if event == EVENT_SYSTEM_FOREGROUND {
        // 작업 표시줄(또는 다른 항상 위 창)이 앞으로 오면 막대(넣어 둔 동안은 감지 창)를 다시 그 위로 + 작업 표시줄 안으로 넣어 보기
        check_soon();
    } else if event == EVENT_OBJECT_LOCATIONCHANGE && id_object == OBJID_WINDOW.0 && hwnd.0 as isize == TRAY.load(Ordering::Relaxed) {
        check_autohide();
        if OVERLAY.load(Ordering::Relaxed) {
            raise();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fullscreen_rule;

    #[test]
    fn oversized_window_is_not_fullscreen_while_taskbar_stays_topmost() {
        // 0.3.6: 모니터보다 크게 그려지는 보통 창 — 셸은 작업 표시줄을 위에 둔다 → 막대도 보임
        assert!(!fullscreen_rule(true, || false));
        // 진짜 전체 화면 — 셸이 작업 표시줄의 항상 위를 뗌 → 막대 숨김
        assert!(fullscreen_rule(true, || true));
        // 모니터를 덮지 않으면 작업 표시줄 상태와 관계없이 아님
        assert!(!fullscreen_rule(false, || true));
    }
}
