//! 메인 창 작업 표시줄 미리보기의 버튼 3개(이전·재생/일시정지·다음) — ITaskbarList3::ThumbBarAddButtons.
//! 메인 창이 작업 표시줄 단추를 가질 때(창을 띄웠거나 최소화했을 때)만 보인다. 숨겨서 트레이로 보내면 단추가 없어지고,
//! 다시 띄우면 탐색기가 "TaskbarButtonCreated"를 다시 보내므로 그때마다 버튼을 새로 붙인다.
//! 아이콘은 그림 파일 없이 코드로 그린다(16px × 배율).

use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HGDIOBJ};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{DefSubclassProc, ITaskbarList3, SetWindowSubclass, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBF_ENABLED, THUMBBUTTON, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, RegisterWindowMessageW, SM_CXSMICON, WM_COMMAND};
use windows::core::w;

pub const PREV: u32 = 1;
pub const PLAY: u32 = 2;
pub const NEXT: u32 = 3;
const THBN_CLICKED: u32 = 0x1800;

struct State {
    hwnd: isize,
    on_click: Box<dyn Fn(u32) + Send + Sync>,
}
static STATE: OnceLock<State> = OnceLock::new();
static CREATED_MSG: OnceLock<u32> = OnceLock::new();
static PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 메인 창에 붙인다. on_click은 이벤트 루프 스레드(창 프로시저)에서 불린다
pub fn install(hwnd: isize, on_click: impl Fn(u32) + Send + Sync + 'static) {
    let msg = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
    let _ = CREATED_MSG.set(msg);
    if STATE.set(State { hwnd, on_click: Box::new(on_click) }).is_err() {
        return;
    }
    unsafe {
        let _ = SetWindowSubclass(HWND(hwnd as _), Some(subclass), 0x7974_6c, 0);
    }
}

/// 재생 상태가 바뀌면 가운데 버튼 아이콘을 바꾼다
pub fn set_playing(playing: bool) {
    if PLAYING.swap(playing, std::sync::atomic::Ordering::Relaxed) == playing {
        return;
    }
    if let Some(st) = STATE.get() {
        let _ = apply(st.hwnd, false);
    }
}

unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    if Some(&msg) == CREATED_MSG.get() {
        let _ = apply(hwnd.0 as isize, true);
    } else if msg == WM_COMMAND && ((wp.0 >> 16) & 0xffff) as u32 == THBN_CLICKED {
        if let Some(st) = STATE.get() {
            (st.on_click)((wp.0 & 0xffff) as u32);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

fn apply(hwnd: isize, add: bool) -> windows::core::Result<()> {
    unsafe {
        let tb: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        tb.HrInit()?;
        let size = GetSystemMetrics(SM_CXSMICON).max(16);
        let playing = PLAYING.load(std::sync::atomic::Ordering::Relaxed);
        let mut btns = [
            button(PREV, Glyph::Prev, "이전 곡", size),
            button(PLAY, if playing { Glyph::Pause } else { Glyph::Play }, if playing { "일시정지" } else { "재생" }, size),
            button(NEXT, Glyph::Next, "다음 곡", size),
        ];
        let r = if add { tb.ThumbBarAddButtons(HWND(hwnd as _), &btns) } else { tb.ThumbBarUpdateButtons(HWND(hwnd as _), &btns) };
        // 작업 표시줄이 아이콘을 복사해 가므로 바로 지운다
        for b in &mut btns {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(b.hIcon);
        }
        r
    }
}

fn button(id: u32, g: Glyph, tip: &str, size: i32) -> THUMBBUTTON {
    let mut b = THUMBBUTTON {
        dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
        iId: id,
        hIcon: make_icon(g, size).unwrap_or_default(),
        dwFlags: THBF_ENABLED,
        ..Default::default()
    };
    for (i, c) in tip.encode_utf16().take(b.szTip.len() - 1).enumerate() {
        b.szTip[i] = c;
    }
    b
}

#[derive(Clone, Copy)]
enum Glyph {
    Prev,
    Play,
    Pause,
    Next,
}

/// 24칸 좌표계(머티리얼 아이콘과 같은 모양)의 점이 도형 안인가
fn inside(g: Glyph, x: f64, y: f64) -> bool {
    let tri = |ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64| {
        let s = |px: f64, py: f64, qx: f64, qy: f64| (x - qx) * (py - qy) - (px - qx) * (y - qy);
        let (d1, d2, d3) = (s(ax, ay, bx, by), s(bx, by, cx, cy), s(cx, cy, ax, ay));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    };
    let rect = |l: f64, t: f64, r: f64, b: f64| x >= l && x <= r && y >= t && y <= b;
    match g {
        Glyph::Play => tri(8.0, 5.0, 8.0, 19.0, 19.0, 12.0),
        Glyph::Pause => rect(6.0, 5.0, 10.0, 19.0) || rect(14.0, 5.0, 18.0, 19.0),
        Glyph::Prev => rect(6.0, 6.0, 8.0, 18.0) || tri(18.0, 6.0, 18.0, 18.0, 9.5, 12.0),
        Glyph::Next => rect(16.0, 6.0, 18.0, 18.0) || tri(6.0, 6.0, 6.0, 18.0, 14.5, 12.0),
    }
}

fn make_icon(g: Glyph, size: i32) -> Option<HICON> {
    let n = size as usize;
    let mut px = vec![0u8; n * n * 4];
    // 4×4 표본으로 가장자리를 부드럽게 (흰색 + 알파)
    for yy in 0..n {
        for xx in 0..n {
            let mut hit = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = (xx as f64 + (sx as f64 + 0.5) / 4.0) * 24.0 / n as f64;
                    let fy = (yy as f64 + (sy as f64 + 0.5) / 4.0) * 24.0 / n as f64;
                    if inside(g, fx, fy) {
                        hit += 1;
                    }
                }
            }
            let a = (hit * 255 / 16) as u8;
            let i = (yy * n + xx) * 4;
            // BGRA, 미리 곱한 알파
            px[i] = a;
            px[i + 1] = a;
            px[i + 2] = a;
            px[i + 3] = a;
        }
    }
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, Some(px.as_ptr() as _));
        let mask_bits = vec![0u8; n.div_ceil(16) * 2 * n];
        let mask = CreateBitmap(size, size, 1, 1, Some(mask_bits.as_ptr() as _));
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        icon
    }
}
