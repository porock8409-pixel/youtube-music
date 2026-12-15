# 시험: 미니 막대를 Shell_TrayWnd 자식으로 넣었다 뺐다 (-Mode child|top)
param([string] $Mode = 'child', [long] $Bar = 0)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class P {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern IntPtr SetParent(IntPtr c, IntPtr p);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern int SetWindowLong(IntPtr h, int i, int v);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("kernel32.dll")] public static extern int GetLastError();
}
"@
[void][P]::SetProcessDpiAwarenessContext([IntPtr](-4))
$b = [IntPtr]$Bar; $tray = [P]::FindWindow('Shell_TrayWnd', [NullString]::Value)
$r = New-Object P+RECT; [void][P]::GetWindowRect($b, [ref]$r); $t = New-Object P+RECT; [void][P]::GetWindowRect($tray, [ref]$t)
$st = [P]::GetWindowLong($b, -16)
if ($Mode -eq 'child') {
  [void][P]::SetWindowLong($b, -16, ($st -band (-bnot 0x80000000)) -bor 0x40000000)
  $old = [P]::SetParent($b, $tray); "setparent old=$old err=$([P]::GetLastError())"
  "swp=" + [P]::SetWindowPos($b, [IntPtr]::Zero, $r.L - $t.L, $r.T - $t.T, $r.R - $r.L, $r.B - $r.T, 0x0010 -bor 0x0020 -bor 0x0040)
} else {
  $old = [P]::SetParent($b, [IntPtr]::Zero); [void][P]::SetWindowLong($b, -16, ($st -band (-bnot 0x40000000)) -bor 0x80000000)
  "swp=" + [P]::SetWindowPos($b, [IntPtr](-1), $r.L, $r.T, $r.R - $r.L, $r.B - $r.T, 0x0010 -bor 0x0020 -bor 0x0040)
}
