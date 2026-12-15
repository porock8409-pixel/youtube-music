# 0.3.8 가사 팝업·막대 자리 시험 도구
#   powershell -File popprobe.ps1 -Action rects [-Proc ytmusic-lite]     # 그 프로세스의 보이는 창(막대·팝업·메인) 사각형(물리 px)
#   powershell -File popprobe.ps1 -Action drag -X 500 -Y 1050 -X2 300 -Y2 1050   # 실제 마우스로 끌기(왼쪽 단추 누른 채 20단계)
#   powershell -File popprobe.ps1 -Action move -X 500 -Y 1050             # 커서만 옮김
param(
  [ValidateSet('rects', 'drag', 'move')] [string] $Action = 'rects',
  [int] $X = 0, [int] $Y = 0, [int] $X2 = 0, [int] $Y2 = 0, [string] $Proc = 'ytmusic-lite'
)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class P {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int InternalGetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  public static string Txt(IntPtr h) { var s = new StringBuilder(256); InternalGetWindowText(h, s, 256); return s.ToString(); }
  public static List<IntPtr> All() {
    var r = new List<IntPtr>(); EnumWindows((h, l) => { r.Add(h); return true; }, IntPtr.Zero);
    var tr = FindWindow("Shell_TrayWnd", null); EnumChildWindows(tr, (h, l) => { r.Add(h); return true; }, IntPtr.Zero);
    return r;
  }
}
"@
[void][P]::SetProcessDpiAwarenessContext([IntPtr](-4))
switch ($Action) {
  'rects' {
    $pids = @(Get-Process -Name $Proc -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
    foreach ($h in [P]::All()) {
      $p = 0; [void][P]::GetWindowThreadProcessId($h, [ref]$p)
      $t = [P]::Txt($h)
      if ($pids -notcontains $p -or -not $t.StartsWith('YouTube Music Lite')) { continue }
      $r = New-Object P+RECT; [void][P]::GetWindowRect($h, [ref]$r)
      '{0} vis={1} x={2} y={3} w={4} h={5} r={6} b={7} dpi={8} "{9}"' -f $h, [int][P]::IsWindowVisible($h), $r.L, $r.T, ($r.R - $r.L), ($r.B - $r.T), $r.R, $r.B, [P]::GetDpiForWindow($h), $t
    }
  }
  'move' { [void][P]::SetCursorPos($X, $Y) }
  'drag' {
    [void][P]::SetCursorPos($X, $Y); Start-Sleep -Milliseconds 400
    [P]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80
    for ($i = 1; $i -le 20; $i++) { [void][P]::SetCursorPos([int]($X + ($X2 - $X) * $i / 20), [int]($Y + ($Y2 - $Y) * $i / 20)); Start-Sleep -Milliseconds 30 }
    Start-Sleep -Milliseconds 100; [P]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
  }
}
