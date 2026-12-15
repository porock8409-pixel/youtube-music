# 시험용 보통 창(전경 앱 역할): 화면 가운데 700x400, 제목 zprobe-host, N초 뒤 닫힘
param([int] $Seconds = 600)
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object System.Windows.Forms.Form; $f.Text = 'zprobe-host'; $f.StartPosition = 'Manual'; $f.SetBounds(500, 250, 700, 400); $f.BackColor = 'SteelBlue'; $f.TopMost = $true
$t = New-Object System.Windows.Forms.Timer; $t.Interval = 1500; $script:k = 0
$t.Add_Tick({ $script:k++; if ($script:k -eq 1) { $f.TopMost = $false }; if ($script:k * 1.5 -ge $Seconds) { $f.Close() } })
$f.Add_Shown({ $t.Start() }); [void]$f.ShowDialog()
