//! 작업 표시줄에 겹친 미니 플레이어 막대를 지킨다 — 타이머 없이 이벤트로만.
//! - 작업 표시줄을 누르면 작업 표시줄이 맨 위로 올라와 막대를 가린다 → 전경 창이 바뀔 때(EVENT_SYSTEM_FOREGROUND) HWND_TOPMOST를 다시 건다.
//! - 전체 화면 앱(전경 창이 모니터 전체를 덮음)이 앞에 있으면 막대를 숨기고, 벗어나면 다시 보인다.
//! - 작업 표시줄 자동 숨김이면 작업 표시줄 창이 움직일 때(EVENT_OBJECT_LOCATIONCHANGE, explorer 프로세스만) 보이는지 보고 따라 숨기고 보인다.
//!   이 훅은 자동 숨김일 때만 건다(마우스 움직임마다 불리는 이벤트라서).
//!
//! SetParent로 Shell_TrayWnd 안에 넣는 방식(TrafficMonitor)은 쓰지 않았다: 다른 프로세스(explorer) 창의 자식이 되면 입력 큐가 묶이고
//! (explorer가 멈추면 우리도 멈춤), WebView2의 DPI·포커스·투명 처리가 보장되지 않고, explorer가 다시 시작하면 창이 사라진다.
//! 대신 소유자 없는 항상 위 도구 창(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE)을 작업 표시줄 자리 위에 올린다.
//! 작업 표시줄을 소유자로 삼는 방법(소유된 창은 소유자 위)도 시험했으나 다른 프로세스 창을 소유자로 거는 SetWindowLongPtr(GWLP_HWNDPARENT)가
//! 오류 없이 무시됐다(0.3.3, Windows 11 26300).
//! 한계(0.3.3 시험): 시작 메뉴·검색을 열었다 닫아 작업 표시줄이 전경으로 남으면 작업 표시줄이 더 높은 z 띠에 머물러 HWND_TOPMOST를
//! 다시 걸어도 그 아래에 있다. 다른 창을 누르는 등 전경이 작업 표시줄을 떠나면 이 훅이 다시 올린다.
//! 작업 표시줄 빈 곳을 누른 경우는 바로 다시 올라온다.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, FindWindowW, GWL_EXSTYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOPMOST, KillTimer, SetTimer, IsWindowVisible, OBJID_WINDOW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, ShowWindow, WINEVENT_OUTOFCONTEXT,
    WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::w;

static MINI: AtomicIsize = AtomicIsize::new(0);
static TRAY: AtomicIsize = AtomicIsize::new(0);
static OVERLAY: AtomicBool = AtomicBool::new(false);
static HIDDEN_FULLSCREEN: AtomicBool = AtomicBool::new(false);
static HIDDEN_AUTOHIDE: AtomicBool = AtomicBool::new(false);
static HOOKS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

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
    raise_soon();
    if overlay && auto_hide {
        check_autohide();
    }
}

pub fn stop() {
    MINI.store(0, Ordering::Relaxed);
    for h in HOOKS.lock().unwrap().drain(..) {
        unsafe {
            let _ = UnhookWinEvent(HWINEVENTHOOK(h as _));
        }
    }
}

fn mini() -> Option<HWND> {
    match MINI.load(Ordering::Relaxed) {
        0 => None,
        h => Some(HWND(h as _)),
    }
}

/// 작업 표시줄은 전경이 된 *조금 뒤에* 스스로 맨 위로 올라오기도 해서, 바로 한 번 + 0.2초·0.7초 뒤 한 번씩 더 올린다
/// (일회성 스레드 타이머 — 불린 뒤 바로 지움, 주기 타이머 아님)
pub fn raise_soon() {
    raise();
    unsafe {
        let _ = SetTimer(None, 0, 200, Some(on_timer));
        let _ = SetTimer(None, 0, 700, Some(on_timer));
    }
}

unsafe extern "system" fn on_timer(_h: HWND, _msg: u32, id: usize, _t: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    raise();
}

fn raise() {
    if let Some(m) = mini() {
        unsafe {
            let _ = SetWindowPos(m, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}

fn apply_visibility() {
    let Some(m) = mini() else { return };
    let hide = HIDDEN_FULLSCREEN.load(Ordering::Relaxed) || HIDDEN_AUTOHIDE.load(Ordering::Relaxed);
    unsafe {
        let vis = IsWindowVisible(m).as_bool();
        if hide && vis {
            let _ = ShowWindow(m, SW_HIDE);
        } else if !hide && !vis {
            let _ = ShowWindow(m, SW_SHOWNOACTIVATE);
            raise_soon();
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

/// 전경 창이 모니터 전체를 덮는가 (바탕 화면·작업 표시줄 제외)
fn is_fullscreen(fg: HWND) -> bool {
    if fg.0.is_null() {
        return false;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(fg, &mut buf) } as usize;
    let class = String::from_utf16_lossy(&buf[..n]);
    if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return false;
    }
    let (r, m) = (rect(fg), monitor_rect(fg));
    r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

/// 자동 숨김 작업 표시줄이 지금 화면에 나와 있는가 (모니터 안에 두께의 절반 넘게 들어와 있으면 나온 것)
fn check_autohide() {
    let tray = TRAY.load(Ordering::Relaxed);
    if tray == 0 {
        return;
    }
    let h = HWND(tray as _);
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
        HIDDEN_FULLSCREEN.store(is_fullscreen(hwnd), Ordering::Relaxed);
        apply_visibility();
        // 작업 표시줄(또는 다른 항상 위 창)이 앞으로 오면 막대를 다시 그 위로
        raise_soon();
    } else if event == EVENT_OBJECT_LOCATIONCHANGE && id_object == OBJID_WINDOW.0 && hwnd.0 as isize == TRAY.load(Ordering::Relaxed) {
        check_autohide();
        if OVERLAY.load(Ordering::Relaxed) {
            raise_soon();
        }
    }
}
