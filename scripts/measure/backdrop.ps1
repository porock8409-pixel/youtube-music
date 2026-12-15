# 캡처용 회색 판: 작업 영역(작업 표시줄 제외)을 덮는 테두리 없는 보통 창 — 다른 앱 내용이 화면 찍기에 들어가지 않게. N초 뒤 닫힘
param([int] $Seconds = 30, [int] $W = 1920, [int] $H = 1020)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class D { [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c); }
"@
[void][D]::SetProcessDpiAwarenessContext([IntPtr](-4))
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object System.Windows.Forms.Form; $f.Text = 'capture-backdrop'; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.SetBounds(0, 0, $W, $H)
$f.BackColor = [System.Drawing.Color]::FromArgb(58, 58, 60); $f.ShowInTaskbar = $false
$t = New-Object System.Windows.Forms.Timer; $t.Interval = $Seconds * 1000; $t.Add_Tick({ $f.Close() })
$f.Add_Shown({ $t.Start() }); [void]$f.ShowDialog()
