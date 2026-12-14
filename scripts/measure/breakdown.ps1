# 진단: 프로세스 트리의 프로세스별 CPU%(12코어 정규화)를 종류(--type)별로 나눠 본다.
#   powershell -File breakdown.ps1 -RootPid <pid> [-Seconds 60]
param([Parameter(Mandatory)] [int] $RootPid, [int] $Seconds = 60)
$cores = [Environment]::ProcessorCount
function Tree([int] $root) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, CommandLine, Name
  $ids = New-Object System.Collections.Generic.List[int]; $q = New-Object System.Collections.Queue; $q.Enqueue($root)
  while ($q.Count) { $id = $q.Dequeue(); if ($ids.Contains($id)) { continue }; $ids.Add($id); $all | Where-Object { $_.ParentProcessId -eq $id } | ForEach-Object { $q.Enqueue([int]$_.ProcessId) } }
  $all | Where-Object { $ids.Contains([int]$_.ProcessId) }
}
$procs = Tree $RootPid
$a = @{}; foreach ($p in $procs) { $g = Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue; if ($g) { $a[[int]$p.ProcessId] = $g.TotalProcessorTime.TotalMilliseconds } }
$t0 = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep -Seconds $Seconds; $ms = $t0.Elapsed.TotalMilliseconds
$total = 0
foreach ($p in $procs) {
  $g = Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue; if (-not $g -or -not $a.ContainsKey([int]$p.ProcessId)) { continue }
  $pct = ($g.TotalProcessorTime.TotalMilliseconds - $a[[int]$p.ProcessId]) / ($ms * $cores) * 100; $total += $pct
  $type = if ($p.CommandLine -match '--type=([\w-]+)') { $Matches[1] } else { 'main' }
  $sub = if ($p.CommandLine -match '--utility-sub-type=([\w.]+)') { $Matches[1] } elseif ($p.CommandLine -match '--renderer-client-id=(\d+)') { 'client ' + $Matches[1] } else { '' }
  '{0,-8} {1,-14} {2,-40} {3,6:N3}%  ws={4:N0}MB' -f $p.ProcessId, $type, $sub, $pct, ($g.WorkingSet64 / 1MB)
}
'TOTAL {0:N3}%' -f $total
