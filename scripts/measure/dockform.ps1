# 시험: 보통 Win32 창(WinForms)을 작업 표시줄 자식으로 넣었을 때 마우스 입력을 받는지. 작업 표시줄 x 600~760에 놓고 N초 동안 받은 이벤트를 찍는다
param([int] $Seconds = 8, [int] $X = 1450)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class P { [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
 [DllImport("user32.dll")] public static extern IntPtr SetParent(IntPtr c, IntPtr p);
 [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
 [DllImport("user32.dll")] public static extern int SetWindowLong(IntPtr h, int i, int v);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
 [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c); }
"@
[void][P]::SetProcessDpiAwarenessContext([IntPtr](-4))
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object System.Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.ShowInTaskbar = $false; $f.BackColor = 'OrangeRed'; $f.StartPosition = 'Manual'; $f.SetBounds(0, 0, 100, 40)
$f.Add_MouseDown({ "mousedown $($_.X),$($_.Y)" | Out-Host }); $f.Add_Click({ 'click' | Out-Host })
$f.Add_Shown({ $h = $f.Handle; $tray = [P]::FindWindow('Shell_TrayWnd', [NullString]::Value)
  $st = [P]::GetWindowLong($h, -16); [void][P]::SetWindowLong($h, -16, ($st -band (-bnot 0x80000000)) -bor 0x40000000)
  "setparent=" + [P]::SetParent($h, $tray) | Out-Host; [void][P]::SetWindowPos($h, [IntPtr]::Zero, $X, 10, 120, 40, 0x0010 -bor 0x0040)
  $t = New-Object System.Windows.Forms.Timer; $t.Interval = $Seconds * 1000; $t.Add_Tick({ $f.Close() }); $t.Start() })
[void]$f.ShowDialog()
