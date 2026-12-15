# 미니 막대 z-order 시험 도구 (0.3.6): 막대가 작업 표시줄에 가려졌는지 보고, 실제 키·마우스 입력을 보내고, 화면을 찍는다.
#   powershell -File zprobe.ps1 -Action state                    # 막대 hwnd, 가운데 점의 WindowFromPoint, 막대 위 창들의 z 순서·band
#   powershell -File zprobe.ps1 -Action keys -Keys "LWIN" / "LWIN,ESC" / "LWIN+A" (+는 함께 누름, ,는 차례로)
#   powershell -File zprobe.ps1 -Action click -X 500 -Y 1050
#   powershell -File zprobe.ps1 -Action shot -Out a.png [-Rect "0,960,1920,1080"]
#   powershell -File zprobe.ps1 -Action watch -Seconds 3 -Every 100   # 그동안 '가려짐' 여부를 시간별로
param(
  [ValidateSet('state', 'keys', 'click', 'shot', 'watch', 'fg', 'band')] [string] $Action = 'state',
  [string] $Keys = '', [int] $X = 0, [int] $Y = 0, [string] $Out = '', [string] $Rect = '',
  [double] $Seconds = 3, [int] $Every = 100, [string] $Proc = 'ytmusic-lite'
)
Add-Type -ReferencedAssemblies System.Drawing @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic; using System.Drawing;
public static class Z {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowBand(IntPtr h, out uint band);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int s);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint f, IntPtr e);
  public static string Cls(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int InternalGetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Txt(IntPtr h) { var s = new StringBuilder(256); InternalGetWindowText(h, s, 256); return s.ToString(); }
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  public static List<IntPtr> Children(IntPtr p) { var r = new List<IntPtr>(); EnumChildWindows(p, (h, l) => { r.Add(h); return true; }, IntPtr.Zero); return r; }
  public static List<IntPtr> All() { var r = new List<IntPtr>(); EnumWindows((h, l) => { r.Add(h); return true; }, IntPtr.Zero); return r; }
  public static uint Band(IntPtr h) { uint b; return GetWindowBand(h, out b) ? b : 0; }
  public static int Cloaked(IntPtr h) { int v; return DwmGetWindowAttribute(h, 14, out v, 4) == 0 ? v : -1; }
  public static IntPtr AtPoint(int x, int y) { var p = new POINT { X = x, Y = y }; return GetAncestor(WindowFromPoint(p), 2); }
  // 그 점의 창이 bar 자신 또는 bar의 자손이면 true (막대가 작업 표시줄 자식일 때도 맞게)
  public static bool OnBar(int x, int y, IntPtr bar) { var p = new POINT { X = x, Y = y }; var h = WindowFromPoint(p); if (Cls(h) == "YTLiteBarSensor") return true; while (h != IntPtr.Zero) { if (h == bar) return true; h = GetAncestor(h, 1); } return false; }
  public static void Shot(string path, int x, int y, int w, int h) {
    using (var b = new Bitmap(w, h)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h)); b.Save(path); }
  }
}
"@
[void][Z]::SetProcessDpiAwarenessContext([IntPtr](-4))
function Desc($h) {
  $r = New-Object Z+RECT; [void][Z]::GetWindowRect($h, [ref]$r); $pid0 = 0; [void][Z]::GetWindowThreadProcessId($h, [ref]$pid0)
  $pn = (Get-Process -Id $pid0 -ErrorAction SilentlyContinue).ProcessName
  $ex = [Z]::GetWindowLong($h, -20); $top = if ($ex -band 8) { 'T' } else { '-' }
  '{0,8} {1,-34} {2,-28} {3} band={4,2} cloak={5} vis={6} [{7},{8},{9},{10}] "{11}"' -f $h, [Z]::Cls($h), $pn, $top, [Z]::Band($h), [Z]::Cloaked($h), [int][Z]::IsWindowVisible($h), $r.L, $r.T, $r.R, $r.B, [Z]::Txt($h)
}
function Bar {
  $pids = @(Get-Process -Name $Proc -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  $tr = [Z]::FindWindow('Shell_TrayWnd', [NullString]::Value)
  # 작업 표시줄 자식으로 넣은 막대: EnumChildWindows가 막대 자신을 빠뜨리는 일이 있어 자손에서 부모를 거슬러 올라가 찾는다
  $kids = foreach ($c in [Z]::Children($tr)) { $x = $c; while ($x -ne [IntPtr]::Zero -and [Z]::GetAncestor($x, 1) -ne $tr) { $x = [Z]::GetAncestor($x, 1) }; $x }
  $cands = @([Z]::All()) + @($kids)
  foreach ($h in $cands) {
    $p = 0; [void][Z]::GetWindowThreadProcessId($h, [ref]$p)
    if ($pids -contains $p -and [Z]::Txt($h).StartsWith('YouTube Music Lite ') -and [Z]::Txt($h) -ne 'YouTube Music Lite' -and -not [Z]::Txt($h).EndsWith([char]0xAC00 + [char]0xC0AC)) { return $h }
  }
  return [IntPtr]::Zero
}
function Covered($bar) {
  # 막대 사각형 안 5점(가운데·네 모서리 안쪽)에서 맨 위 창이 막대인지
  $r = New-Object Z+RECT; [void][Z]::GetWindowRect($bar, [ref]$r)
  $pts = @(@((($r.L + $r.R) / 2), (($r.T + $r.B) / 2)), @(($r.L + 6), ($r.T + 6)), @(($r.R - 6), ($r.T + 6)), @(($r.L + 6), ($r.B - 6)), @(($r.R - 6), ($r.B - 6)))
  $n = 0; foreach ($p in $pts) { if (-not [Z]::OnBar([int]$p[0], [int]$p[1], $bar)) { $n++ } }
  return $n
}
$VK = @{ LWIN = 0x5B; ESC = 0x1B; A = 0x41; N = 0x4E; W = 0x57; S = 0x53; TAB = 0x09; ALT = 0x12; MENU = 0x12; SHIFT = 0x10; CTRL = 0x11; ENTER = 0x0D }
switch ($Action) {
  'state' {
    $bar = Bar
    $fg = [Z]::GetForegroundWindow()
    "fg: $(Desc $fg)"
    if ($bar -eq [IntPtr]::Zero) { 'bar: (none)'; break }
    "bar: $(Desc $bar) parent=$([Z]::GetAncestor($bar, 1))"
    "covered-points: $(Covered $bar)/5 (sensor = 0.3.6 보이지 않는 감지 창 — 그 아래 막대가 보임)"
    $all = [Z]::All(); $tr = [IntPtr]::Zero; foreach ($h in $all) { if ([Z]::Cls($h) -eq 'Shell_TrayWnd') { $tr = $h } }
    "tray: $(Desc $tr) zidx=$($all.IndexOf($tr)) barzidx=$($all.IndexOf($bar))"
    $r = New-Object Z+RECT; [void][Z]::GetWindowRect($bar, [ref]$r)
    'z-order (top first) of visible windows overlapping bar:'
    foreach ($h in [Z]::All()) {
      if (-not [Z]::IsWindowVisible($h)) { continue }
      $q = New-Object Z+RECT; [void][Z]::GetWindowRect($h, [ref]$q)
      if ($q.R -le $r.L -or $q.L -ge $r.R -or $q.B -le $r.T -or $q.T -ge $r.B) { continue }
      '  ' + (Desc $h)
      if ($h -eq $bar) { break }
    }
  }
  'fg' { Desc ([Z]::GetForegroundWindow()) }
  'band' { $t0 = [DateTime]::Now; $prev = ''; $tr = [Z]::FindWindow('Shell_TrayWnd', [NullString]::Value); $bar = Bar
    while ($true) { $cur = 'trayband={0} fg={1} covered={2}/5' -f [Z]::Band($tr), [Z]::Cls([Z]::GetForegroundWindow()), (Covered $bar)
      $ms = ([DateTime]::Now - $t0).TotalMilliseconds
      if ($cur -ne $prev) { '{0,6:N0} ms {1}' -f $ms, $cur; $prev = $cur }
      if ($ms -gt $Seconds * 1000) { break }; Start-Sleep -Milliseconds $Every } }
  'keys' {
    foreach ($step in $Keys.Split(',')) {
      $ks = $step.Split('+') | ForEach-Object { [byte]$VK[$_.Trim().ToUpper()] }
      foreach ($k in $ks) { [Z]::keybd_event($k, 0, $(if ($k -eq 0x5B) { 1 } else { 0 }), [IntPtr]::Zero) }
      Start-Sleep -Milliseconds 40
      [array]::Reverse($ks); foreach ($k in $ks) { [Z]::keybd_event($k, 0, $(if ($k -eq 0x5B) { 3 } else { 2 }), [IntPtr]::Zero) }
      Start-Sleep -Milliseconds 700
    }
  }
  'click' { [void][Z]::SetCursorPos($X, $Y); Start-Sleep -Milliseconds 60; [Z]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 40; [Z]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero) }
  'shot' {
    if ($Rect) { $a = $Rect.Split(',') | ForEach-Object { [int]$_ } } else { $a = @(0, 960, 1920, 1080) }
    [Z]::Shot($Out, $a[0], $a[1], $a[2] - $a[0], $a[3] - $a[1]); "saved $Out"
  }
  'watch' {
    $bar = Bar; $t0 = [DateTime]::Now; $prev = -1
    while (([DateTime]::Now - $t0).TotalSeconds -lt $Seconds) {
      $c = Covered $bar
      if ($c -ne $prev) { '{0,6:N0} ms covered={1}/5 fg={2}' -f ([DateTime]::Now - $t0).TotalMilliseconds, $c, [Z]::Cls([Z]::GetForegroundWindow()); $prev = $c }
      Start-Sleep -Milliseconds $Every
    }
    '{0,6:N0} ms end covered={1}/5' -f ([DateTime]::Now - $t0).TotalMilliseconds, (Covered $bar)
  }
}
