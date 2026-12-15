# 시험용 '모니터보다 큰 보통 창'(0.3.6에서 찾은 전체 화면 오판 재현 — 이 PC의 Moru 창: WS_OVERLAPPEDWINDOW, 최대화 아님, [-9,-9,1929,1089]).
# -Framed 1(기본): 테두리 있는 창 = 셸은 전체 화면으로 안 봄. -Framed 0: 테두리 없음 = 셸도 전체 화면으로 봄(작업 표시줄 내려감)
param([int] $Seconds = 600, [int] $Framed = 1)
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class D { [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c); }
"@
[void][D]::SetProcessDpiAwarenessContext([IntPtr](-4))
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object System.Windows.Forms.Form; $f.Text = 'zprobe-big'; $f.FormBorderStyle = $(if ($Framed) { 'Sizable' } else { 'None' }); $f.StartPosition = 'Manual'; $f.BackColor = 'DimGray'; $f.TopMost = $true
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $f.SetBounds($b.X - 9, $b.Y - 9, $b.Width + 18, $b.Height + 18)
$t = New-Object System.Windows.Forms.Timer; $t.Interval = 1500; $script:k = 0
$t.Add_Tick({ $script:k++; if ($script:k -eq 1) { $f.TopMost = $false }; if ($script:k * 1.5 -ge $Seconds) { $f.Close() } })
$f.Add_Shown({ $t.Start() }); [void]$f.ShowDialog()
