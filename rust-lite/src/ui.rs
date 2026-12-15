//! 미니 플레이어·가사 팝업 창 — 기존판 renderer/mini-player.html, renderer/mini-lyrics-popup.html의 사본(rust-lite/ui/,
//! 0.3.0에서 마퀴는 마우스를 올렸을 때만·외부 문자열 이스케이프로 고침)을 두 번째·세 번째 WebView에 띄운다. 같은 WebView2 환경(같은 프로필·같은 인자)을 써서
//! 브라우저·GPU 프로세스는 YouTube 창과 공유하고, 렌더러만 늘어난다.
//! 창은 필요할 때 만들고 숨길 때 없앤다 (숨긴 WebView를 남겨 두면 렌더러 메모리를 계속 쥔다).

use std::borrow::Cow;
use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Window, WindowBuilder};
use wry::http::Response;
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

const MINI_HTML: &str = include_str!("../ui/mini-player.html");
const POPUP_HTML: &str = include_str!("../ui/mini-lyrics-popup.html");
const BRIDGE_JS: &str = include_str!("bridge.js");

/// 미니 플레이어 크기 (DIP). 0.3.3: 기본은 작업 표시줄 위에 붙는 막대 — 너비 340, 높이는 실제 작업 표시줄 두께
/// (보통 48, 못 읽으면 48). 확장은 기존판 그대로 360×300. 가사 팝업 360×320
pub const MINI_COMPACT: (f64, f64) = (340.0, 48.0);
pub const MINI_EXPANDED: (f64, f64) = (360.0, 300.0);
pub const POPUP: (f64, f64) = (360.0, 320.0);
pub const MARGIN: f64 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mini,
    Popup,
}

pub struct UiWin {
    pub window: Window,
    pub webview: WebView,

}

impl UiWin {
    pub fn emit(&self, ch: &str, data: &serde_json::Value) {
        let _ = self.webview.evaluate_script(&format!("window.__ui&&window.__ui.emit({},{})", serde_json::Value::from(ch), data));
    }
    pub fn resolve(&self, id: u64, data: &serde_json::Value) {
        let _ = self.webview.evaluate_script(&format!("window.__ui&&window.__ui.resolve({id},{data})"));
    }
    pub fn hwnd(&self) -> isize {
        self.window.hwnd()
    }
    pub fn scale(&self) -> f64 {
        self.window.scale_factor()
    }
    pub fn pos(&self) -> (i32, i32) {
        self.window.outer_position().map(|p| (p.x, p.y)).unwrap_or((0, 0))
    }
    pub fn size_px(&self) -> (i32, i32) {
        let s = self.window.outer_size();
        (s.width as i32, s.height as i32)
    }
    pub fn set_pos(&self, x: i32, y: i32) {
        if crate::overlay::is_docked() && self.is_child() {
            // 0.3.6: 작업 표시줄 안에 넣어 둔 막대는 부모 기준 좌표로 옮긴다 (tao는 화면 좌표로 SetWindowPos)
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos};
            let (cx, cy) = crate::overlay::to_window_coords(self.hwnd(), x, y);
            unsafe {
                let _ = SetWindowPos(HWND(self.hwnd() as _), None, cx, cy, 0, 0, SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
            return;
        }
        self.window.set_outer_position(PhysicalPosition::new(x, y));
    }
    /// 다른 창의 자식(작업 표시줄 안에 넣어 둔 미니 막대)인가
    fn is_child(&self) -> bool {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongPtrW, WS_CHILD};
        unsafe { GetWindowLongPtrW(HWND(self.hwnd() as _), GWL_STYLE) & WS_CHILD.0 as isize != 0 }
    }
    /// 위치·크기(물리 픽셀). 다른 배율 모니터로 옮기면 tao가 크기를 바꾸므로 옮긴 뒤 크기를 다시 맞춘다
    /// (tao의 set_inner_size는 확장→막대 전환 때 크기가 어긋나는 일이 있어(0.3.3 시험: 425×50 대신 354×42) SetWindowPos로 직접 한다.
    /// 테두리 없는 창이라 바깥 크기 = 안쪽 크기. WebView는 WM_SIZE를 받아 따라온다)
    pub fn set_rect(&self, r: (i32, i32, i32, i32)) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos};
        let h = HWND(self.hwnd() as _);
        // 작업 표시줄 안에 넣어 둔 동안은 부모 기준 좌표 (보통은 그대로)
        let (x, y) = crate::overlay::to_window_coords(self.hwnd(), r.0, r.1);
        let r = (x, y, r.2, r.3);
        unsafe {
            // 다른 배율 모니터로 옮기면 WM_DPICHANGED로 크기가 바뀌므로 한 번 더 맞춘다
            for _ in 0..2 {
                let _ = SetWindowPos(h, None, r.0, r.1, r.2, r.3, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
        }
    }
    /// 포커스를 뺏지 않고 보인다 (미니 플레이어: 다른 앱에서 타자 치던 중에 떠도 입력이 끊기지 않게)
    pub fn show_no_activate(&self) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        unsafe {
            let _ = ShowWindow(HWND(self.hwnd() as _), SW_SHOWNOACTIVATE);
        }
    }
}

/// 모니터 작업 영역(작업 표시줄 제외, 물리 픽셀). hwnd가 있으면 그 창의 모니터, 없으면 마우스가 있는 모니터
pub fn work_area(hwnd: Option<isize>) -> (i32, i32, i32, i32) {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mon = match hwnd {
            Some(h) => MonitorFromWindow(HWND(h as _), MONITOR_DEFAULTTONEAREST),
            None => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
            }
        };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let r = mi.rcWork;
            return (r.left, r.top, r.right - r.left, r.bottom - r.top);
        }
    }
    (0, 0, 1920, 1040)
}

/// 작업 표시줄 위치 — SHAppBarMessage(ABM_GETTASKBARPOS). edge: 0=왼쪽 1=위 2=오른쪽 3=아래 (ABE_*)
#[derive(Clone, Copy, Debug)]
pub struct Taskbar {
    pub edge: u32,
    /// 작업 표시줄 사각형(물리 픽셀 l, t, r, b)
    pub rect: (i32, i32, i32, i32),
    /// 작업 표시줄 두께(물리 픽셀). 위·아래면 높이, 왼쪽·오른쪽이면 너비
    pub thickness: i32,
    pub auto_hide: bool,
    /// 작업 표시줄이 있는 모니터의 작업 영역(물리 픽셀 x, y, w, h)과 배율
    pub work: (i32, i32, i32, i32),
    pub scale: f64,
    /// 알림 영역(TrayNotifyWnd)의 왼쪽 x, 시작 단추(Start)의 왼쪽 x, 앱 아이콘 무리의 오른쪽 x (찾은 것만)
    pub tray_left: Option<i32>,
    pub start_left: Option<i32>,
    pub icons_right: Option<i32>,
}

impl Taskbar {
    pub fn horizontal(&self) -> bool {
        self.edge == 1 || self.edge == 3
    }
    fn dip(&self, v: f64) -> i32 {
        (v * self.scale).round() as i32
    }
}

fn child_rect(parent: windows::Win32::Foundation::HWND, class: windows::core::PCWSTR) -> Option<(windows::Win32::Foundation::RECT, bool)> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowRect, IsWindowVisible};
    unsafe {
        let h = FindWindowExW(Some(parent), None, class, None).ok()?;
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        (r.right > r.left).then_some((r, IsWindowVisible(h).as_bool()))
    }
}

pub fn taskbar() -> Option<Taskbar> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromRect};
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::Shell::{ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage};
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};
    use windows::core::w;
    unsafe {
        let mut abd = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
        if SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) == 0 {
            return None;
        }
        let rc = abd.rc;
        let mut st = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
        let auto_hide = (SHAppBarMessage(ABM_GETSTATE, &mut st) as u32 & ABS_AUTOHIDE) != 0;
        let mon = MonitorFromRect(&rc, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return None;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        let scale = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() { dx as f64 / 96.0 } else { 1.0 };
        let w = mi.rcWork;
        let edge = abd.uEdge;
        let thickness = if edge == 1 || edge == 3 { rc.bottom - rc.top } else { rc.right - rc.left };
        // 작업 표시줄 안의 자리: 알림 영역(Windows 10·11 모두 TrayNotifyWnd), 시작 단추(Windows 11은 숨긴 창이지만 자리는 맞다),
        // 앱 아이콘 — Windows 10은 MSTaskListWClass가 보이고 자리가 맞다. Windows 11(가운데 정렬)은 이 창이 숨겨져 있고 자리도
        // 안 맞으므로, 아이콘 무리가 가운데 대칭이라는 점으로 오른쪽 끝 = 왼쪽 + 오른쪽 - 시작 단추 왼쪽.
        let (mut tray_left, mut start_left, mut icons_right) = (None, None, None);
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), None) {
            tray_left = child_rect(tray, w!("TrayNotifyWnd")).map(|(r, _)| r.left);
            start_left = child_rect(tray, w!("Start")).map(|(r, _)| r.left);
            let list = FindWindowExW(Some(tray), None, w!("ReBarWindow32"), None)
                .and_then(|rebar| FindWindowExW(Some(rebar), None, w!("MSTaskSwWClass"), None))
                .ok()
                .and_then(|sw| child_rect(sw, w!("MSTaskListWClass")));
            icons_right = match (list, start_left) {
                (Some((r, true)), _) => Some(r.right),
                (_, Some(sl)) if sl > rc.left + (rc.right - rc.left) / 8 => Some(rc.left + rc.right - sl),
                _ => None,
            };
        }
        Some(Taskbar {
            edge,
            rect: (rc.left, rc.top, rc.right, rc.bottom),
            thickness,
            auto_hide,
            work: (w.left, w.top, w.right - w.left, w.bottom - w.top),
            scale,
            tray_left,
            start_left,
            icons_right,
        })
    }
}

/// 작업 표시줄에 겹친 막대가 움직일 수 있는 x 범위(물리, [왼쪽, 오른쪽 끝]) — 알림 영역은 덮지 않는다
pub fn overlay_track(tb: &Taskbar) -> (i32, i32) {
    let (l, _, r, _) = tb.rect;
    let right = tb.tray_left.filter(|&t| t > l && t <= r).map(|t| t - tb.dip(4.0)).unwrap_or(r);
    (l, right)
}

/// 작업 표시줄 위에 겹쳐 놓을 막대 자리(물리 x, y, w, h). 가로 작업 표시줄에서만. 자리가 없으면 None(→ 바로 위에 띄움).
/// - 높이: 작업 표시줄 두께 - 위아래 4 DIP씩, 세로 가운데.
/// - left_dip: 사용자가 끌어 놓은 자리(작업 표시줄 왼쪽 끝에서 DIP). 없으면 기본 자리:
///   ① 앱 아이콘 오른쪽 ~ 알림 영역 왼쪽 빈 곳(알림 영역 바로 왼쪽에 붙임), ② 모자라면 왼쪽 끝 ~ 시작 단추 사이 빈 곳(시작 단추 바로 왼쪽),
///   ③ 둘 다 최소 너비(MIN_OVERLAY_W)보다 좁으면 None. 아이콘 자리를 모르면 ①을 알림 영역 왼쪽까지 전부로 본다.
pub const MIN_OVERLAY_W: f64 = 240.0;
pub fn overlay_rect(tb: &Taskbar, width_dip: f64, left_dip: Option<f64>) -> Option<(i32, i32, i32, i32)> {
    if !tb.horizontal() {
        return None;
    }
    let (l, t, _, b) = tb.rect;
    let inset = tb.dip(4.0);
    let h = (b - t - 2 * inset).max(tb.dip(24.0));
    let y = t + (b - t - h) / 2;
    let full = tb.dip(width_dip);
    let (lo, hi) = overlay_track(tb);
    if let Some(ld) = left_dip {
        let w = full.min(hi - lo);
        let x = (l + tb.dip(ld)).clamp(lo, hi - w);
        return Some((x, y, w, h));
    }
    let pad = tb.dip(8.0);
    let min = tb.dip(MIN_OVERLAY_W);
    let right_gap = (tb.icons_right.map(|r| r + pad).unwrap_or(lo).max(lo), hi);
    if right_gap.1 - right_gap.0 >= min {
        let w = full.min(right_gap.1 - right_gap.0);
        return Some((right_gap.1 - w, y, w, h));
    }
    if let Some(sl) = tb.start_left {
        let left_gap = (lo, sl - pad);
        if left_gap.1 - left_gap.0 >= min {
            let w = full.min(left_gap.1 - left_gap.0);
            return Some((left_gap.1 - w, y, w, h));
        }
    }
    None
}

/// 막대 미니 플레이어를 작업 표시줄 **바로 위**에 띄울 때의 자리(물리 픽셀 x, y, w, h) — 겹칠 자리가 없거나 '띄우기'를 고른 때, 확장 모드.
/// - 작업 표시줄이 아래(기본): 막대 아래 변이 작업 표시줄 위 변에 닿는다(작업 영역 아래 끝). 위: 작업 표시줄 바로 아래.
///   왼쪽·오른쪽(세로 작업 표시줄): 작업 영역 아래 끝, 작업 표시줄 쪽 가장자리에 붙인다.
/// - 높이 = 작업 표시줄 두께(위·아래일 때, 32~80 DIP로 제한), 세로 작업 표시줄이면 48 DIP.
/// - anchor_left: 왼쪽 끝 기준(아니면 오른쪽 끝 = 알림 영역 위). offset_dip: 기준 끝에서 떨어진 거리(끌어서 정함).
/// - 작업 영역 밖으로 나가지 않게 자른다 → 작업 표시줄을 덮지 않는다.
pub fn dock_rect(tb: &Taskbar, size_dip: (f64, f64), compact: bool, anchor_left: bool, offset_dip: f64) -> (i32, i32, i32, i32) {
    let s = tb.scale;
    let (ax, ay, aw, ah) = tb.work;
    let w = ((size_dip.0 * s).round() as i32).min(aw);
    let h = if compact {
        let def = (size_dip.1 * s).round() as i32;
        let t = if tb.horizontal() { tb.thickness } else { def };
        // 자동 숨김이면 보이는 두께가 몇 픽셀뿐이라 기본값을 쓴다
        let t = if tb.auto_hide || t < (24.0 * s) as i32 { def } else { t };
        t.clamp((32.0 * s) as i32, (80.0 * s) as i32)
    } else {
        (size_dip.1 * s).round() as i32
    }
    .min(ah);
    let off = (offset_dip.max(0.0) * s).round() as i32;
    let x = if anchor_left { ax + off } else { ax + aw - w - off };
    let x = x.clamp(ax, ax + aw - w);
    let y = if tb.edge == 1 { ay } else { ay + ah - h };
    (x, y, w, h)
}

/// 0.3.8: 가사 팝업 기본 높이·최소 높이(DIP). 사용자가 위(아래) 가장자리를 끌어 바꾼 높이는 `miniPlayer.popupHeight`에 기억
pub const POPUP_H: f64 = 360.0;
pub const POPUP_MIN_H: f64 = 200.0;

/// 0.3.8: 막대에 붙인 가사 팝업 자리(물리 x, y, w, h)와 막대 위쪽인지.
/// - 너비·왼쪽 = 막대(작업 영역 안으로 자름). 높이 = `h`(작업 영역 높이를 넘지 않음).
/// - `above_y`: 위에 놓을 때 팝업 아래 변이 닿을 y(작업 표시줄에 겹친 막대면 작업 표시줄 위 변, 띄운 막대면 막대 위 변).
///   `below_y`: 아래에 놓을 때 팝업 위 변의 y. 막대가 화면 아래쪽 반이면 위를, 위쪽 반이면 아래를 먼저 보고, 자리가 모자라면 반대쪽,
///   둘 다 모자라면 넓은 쪽에 놓고 높이를 줄인다.
pub fn popup_rect(bar: (i32, i32, i32, i32), area: (i32, i32, i32, i32), above_y: i32, below_y: i32, h: i32) -> ((i32, i32, i32, i32), bool) {
    let (ax, ay, aw, ah) = area;
    let w = bar.2.min(aw).max(1);
    let x = bar.0.clamp(ax, ax + aw - w);
    let h = h.min(ah).max(1);
    let room_above = above_y - ay;
    let room_below = ay + ah - below_y;
    let prefer_above = bar.1 + bar.3 / 2 >= ay + ah / 2;
    let above = match (room_above >= h, room_below >= h) {
        (true, true) => prefer_above,
        (true, false) => true,
        (false, true) => false,
        (false, false) => room_above >= room_below,
    };
    if above {
        let h = h.min(room_above.max(1));
        ((x, above_y - h, w, h), true)
    } else {
        let h = h.min(room_below.max(1));
        ((x, below_y, w, h), false)
    }
}

/// 끌어 놓은 막대의 x(물리)에서 기준 끝과 거리(DIP)를 구한다 — 가까운 쪽 끝을 기준으로
pub fn dock_offset(tb: &Taskbar, x: i32, w: i32) -> (bool, f64) {
    let (ax, _, aw, _) = tb.work;
    let left = (x - ax).max(0);
    let right = (ax + aw - (x + w)).max(0);
    if left < right { (true, left as f64 / tb.scale) } else { (false, right as f64 / tb.scale) }
}

/// 작업 표시줄 색 — 시스템 테마(HKCU\...\Themes\Personalize\SystemUsesLightTheme, 없으면 어두움)
pub fn system_light_theme() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut v: u32 = 0;
    let mut n = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as _),
            Some(&mut n),
        )
        .is_ok()
            && v == 1
    }
}

/// 기존판 getWidgetPosition: 설정한 모서리 + 여백 12
pub fn corner_pos(area: (i32, i32, i32, i32), size: (i32, i32), corner: &str, scale: f64) -> (i32, i32) {
    let m = (MARGIN * scale).round() as i32;
    let (ax, ay, aw, ah) = area;
    let x = if corner.contains("right") { ax + aw - size.0 - m } else { ax + m };
    let y = if corner.contains("bottom") { ay + ah - size.1 - m } else { ay + m };
    (x, y)
}

pub fn build<T: 'static>(
    target: &EventLoopWindowTarget<T>,
    ctx: &mut WebContext,
    kind: Kind,
    size: (f64, f64),
    browser_args: &str,
    proxy: EventLoopProxy<T>,
    to_event: fn(Kind, String) -> T,
) -> Option<UiWin> {
    let window = WindowBuilder::new()
        .with_title(if kind == Kind::Mini { "YouTube Music Lite 미니 플레이어" } else { "YouTube Music Lite 가사" })
        .with_inner_size(LogicalSize::new(size.0, size.1))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_maximizable(false)
        .with_minimizable(false)
        .with_visible(false)
        .with_skip_taskbar(true)
        .with_undecorated_shadow(false)
        // 미니 플레이어는 눌러도 활성 창이 되지 않는다(WS_EX_NOACTIVATE) — 포커스를 뺏지 않음. 팝업은 검색 입력이 있어 그대로
        .with_focusable(kind != Kind::Mini)
        .with_focused(false)
        .with_window_icon(crate::window_icon(false))
        .build(target)
        .ok()?;
    let page = if kind == Kind::Mini { "mini.html" } else { "popup.html" };
    let webview = crate::common_webview(WebViewBuilder::new_with_web_context(ctx), browser_args)
        .with_url(format!("http://ytl.localhost/{page}"))
        .with_custom_protocol("ytl".into(), |_id, req| {
            let body: &'static str = match req.uri().path() {
                "/mini.html" => MINI_HTML,
                "/popup.html" => POPUP_HTML,
                _ => "",
            };
            Response::builder()
                .status(if body.is_empty() { 404 } else { 200 })
                .header("Content-Type", "text/html; charset=utf-8")
                .body(Cow::Borrowed(body.as_bytes()))
                .unwrap()
        })
        .with_initialization_script_for_main_only(BRIDGE_JS, true)
        .with_ipc_handler(move |req| {
            let _ = proxy.send_event(to_event(kind, req.body().clone()));
        })
        .with_navigation_handler(|url| url.starts_with("http://ytl.localhost/"))
        .with_transparent(true)
        // Ctrl+휠은 기존판처럼 투명도 조절에 쓴다 → WebView 확대/축소 끔
        .with_hotkeys_zoom(false)
        .with_browser_accelerator_keys(false)
        .build(&window)
        .ok()?;
    Some(UiWin { window, webview })
}

/// 클립보드에 글자 쓰기 (미니 플레이어 우클릭 메뉴 "곡 링크/제목 복사")
pub fn set_clipboard(text: &str) {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                let _ = GlobalUnlock(h);
                let _ = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(h.0)));
            } else {
                let _ = windows::Win32::Foundation::GlobalFree(Some(HGLOBAL(h.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 이 PC와 같은 1920×1080, 125%, 아래 작업 표시줄 60px(48 DIP)
    fn tb(icons_right: Option<i32>, start_left: Option<i32>) -> Taskbar {
        Taskbar {
            edge: 3,
            rect: (0, 1020, 1920, 1080),
            thickness: 60,
            auto_hide: false,
            work: (0, 0, 1920, 1020),
            scale: 1.25,
            tray_left: Some(1585),
            start_left,
            icons_right,
        }
    }

    #[test]
    fn overlay_goes_left_of_tray_when_room() {
        // 아이콘이 1000에서 끝나면 오른쪽 빈 곳(1010~1580)에 340 DIP = 425px, 알림 영역 왼쪽 4 DIP(5px) 앞에 붙임
        let r = overlay_rect(&tb(Some(1000), Some(700)), 340.0, None).unwrap();
        assert_eq!(r, (1580 - 425, 1025, 425, 50));
    }

    #[test]
    fn overlay_uses_left_gap_when_right_gap_small() {
        // 아이콘 1429까지(빈 곳 150px) → 시작 단추(491) 왼쪽 빈 곳, 시작 단추 앞 8 DIP(10px)
        let r = overlay_rect(&tb(Some(1429), Some(491)), 340.0, None).unwrap();
        assert_eq!(r, (481 - 425, 1025, 425, 50));
    }

    #[test]
    fn overlay_none_when_no_room_or_vertical() {
        assert!(overlay_rect(&tb(Some(1429), Some(200)), 340.0, None).is_none());
        let mut v = tb(None, None);
        v.edge = 0;
        assert!(overlay_rect(&v, 340.0, None).is_none());
    }

    #[test]
    fn overlay_dragged_position_is_clamped_before_tray() {
        let t = tb(Some(1429), Some(491));
        assert_eq!(overlay_rect(&t, 340.0, Some(100.0)).unwrap().0, 125);
        // 알림 영역(1585 - 5)을 넘지 않음
        assert_eq!(overlay_rect(&t, 340.0, Some(5000.0)).unwrap().0, 1580 - 425);
    }

    #[test]
    fn popup_matches_overlay_bar_and_sits_on_taskbar() {
        // 125%: 막대 (56, 1025, 425, 50), 작업 표시줄 위 변 1020, 높이 360 DIP = 450
        let t = tb(Some(1429), Some(491));
        let bar = overlay_rect(&t, 340.0, None).unwrap();
        let (r, above) = popup_rect(bar, t.work, t.rect.1, t.rect.3, 450);
        assert!(above);
        assert_eq!(r, (bar.0, 1020 - 450, bar.2, 450));
        // 100%: 막대 340 px, 작업 표시줄 48 px
        let t1 = Taskbar { rect: (0, 1032, 1920, 1080), thickness: 48, work: (0, 0, 1920, 1032), scale: 1.0, tray_left: Some(1600), start_left: Some(600), icons_right: Some(1320), ..t };
        let bar1 = overlay_rect(&t1, 340.0, Some(700.0)).unwrap();
        let (r1, _) = popup_rect(bar1, t1.work, t1.rect.1, t1.rect.3, 360);
        assert_eq!(r1, (700, 1032 - 360, 340, 360));
    }

    #[test]
    fn popup_clamped_and_flips_below() {
        // 막대가 작업 영역 왼쪽 밖으로 걸치면 팝업은 화면 안으로 자름
        let (r, _) = popup_rect((-30, 960, 425, 60), (0, 0, 1920, 1020), 960, 1020, 450);
        assert_eq!(r.0, 0);
        // 띄운 막대가 화면 위쪽에 있으면 아래로
        let (r, above) = popup_rect((100, 10, 425, 60), (0, 0, 1920, 1020), 10, 70, 450);
        assert!(!above);
        assert_eq!(r, (100, 70, 425, 450));
        // 위·아래 모두 모자라면 넓은 쪽에 맞춰 줄임
        let (r, above) = popup_rect((100, 300, 425, 60), (0, 0, 1920, 600), 300, 360, 450);
        assert!(above);
        assert_eq!(r, (100, 0, 425, 300));
    }

    #[test]
    fn float_bar_sits_on_taskbar_top_edge() {
        let r = dock_rect(&tb(None, None), (340.0, 48.0), true, false, 0.0);
        assert_eq!(r, (1920 - 425, 960, 425, 60));
        let (left, off) = dock_offset(&tb(None, None), 100, 425);
        assert!(left && (off - 80.0).abs() < 1e-9);
    }
}
