# 전체 화면 판정 시험: 셸의 판단(SHQueryUserNotificationState, 작업 표시줄 WS_EX_TOPMOST)을 본다. -Form 이면 테두리 없는 전체 화면 창을 N초 띄움
param([int] $Form = 0)
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing @"
using System; using System.Runtime.InteropServices;
public static class F {
  [DllImport("shell32.dll")] public static extern int SHQueryUserNotificationState(out int s);
  [DllImport("user32.dll")] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  public static string Now() { int s; SHQueryUserNotificationState(out s); var t = FindWindow("Shell_TrayWnd", null); return "quns=" + s + " trayTopmost=" + ((GetWindowLong(t, -20) & 8) != 0) + " fgZoomed=" + IsZoomed(GetForegroundWindow()); }
}
"@
[void][F]::SetProcessDpiAwarenessContext([IntPtr](-4))
"now: " + [F]::Now()
if ($Form -gt 0) {
  $f = New-Object System.Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $f.BackColor = 'DarkSlateGray'; $f.TopMost = $true
  $t = New-Object System.Windows.Forms.Timer; $t.Interval = 500; $script:n = 0
  $t.Add_Tick({ $script:n++; if ($script:n -eq 2) { $f.TopMost = $false }; "form t=$($script:n*500)ms: " + [F]::Now() | Out-Host; if ($script:n * 500 -ge $Form * 1000) { $f.Close() } })
  $f.Add_Shown({ $f.Activate(); $t.Start() }); [void]$f.ShowDialog(); "after: " + [F]::Now()
}
