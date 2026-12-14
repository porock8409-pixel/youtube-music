# 프로세스 트리 CPU·메모리 측정
#   powershell -File measure.ps1 -RootPid <pid> -Label "lite-visible" [-Warmup 30] [-Runs 3] [-Seconds 60] [-OutCsv results.csv]
#
# 대상: RootPid와 그 모든 자손 프로세스(Win32_Process.ParentProcessId 재귀). 예) ytmusic-lite.exe + msedgewebview2.exe 전부,
#       electron.exe(메인) + 렌더러/GPU/유틸리티 electron.exe 전부. 다른 앱의 msedgewebview2.exe는 트리에 없으므로 빠진다.
# CPU%: 구간 시작·끝의 TotalProcessorTime 차이 합 / (구간 실측 시간 × 논리 코어 수) × 100
#       → "전체 CPU 대비(코어 정규화)" 값. 작업 관리자 '세부 정보' 탭과 같은 기준. 1코어 100% 기준으로는 × 코어 수.
#       구간 중 새로 생긴 프로세스는 시작값 0으로, 구간 중 사라진 프로세스는 마지막 관측값까지 계산.
# 메모리: 구간 중 10초마다 트리 합계를 재서 평균. PrivateWS = 'Working Set - Private'(작업 관리자 '메모리' 열 기준),
#        Private = PrivateMemorySize64(Private Bytes/Commit — Chromium GPU 프로세스 예약 커밋 때문에 크게 나옴),
#        WS = WorkingSet64(공유 페이지 포함이라 프로세스 합은 과대 계상될 수 있음).
param(
  [Parameter(Mandatory)] [int] $RootPid,
  [Parameter(Mandatory)] [string] $Label,
  [int] $Warmup = 30, [int] $Runs = 3, [int] $Seconds = 60, [int] $MemEvery = 10,
  [string] $OutCsv = ''
)
$ErrorActionPreference = 'Stop'
$cores = [Environment]::ProcessorCount

function Get-Tree([int] $root) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
  $kids = @{}
  foreach ($p in $all) { $k = [int]$p.ParentProcessId; if (-not $kids.ContainsKey($k)) { $kids[$k] = @() }; $kids[$k] += [int]$p.ProcessId }
  $out = New-Object System.Collections.Generic.List[int]
  $q = New-Object System.Collections.Queue; $q.Enqueue($root)
  while ($q.Count) { $id = $q.Dequeue(); if ($out.Contains($id)) { continue }; $out.Add($id); if ($kids.ContainsKey($id)) { $kids[$id] | ForEach-Object { $q.Enqueue($_) } } }
  return $out
}

function Snap([int] $root) {
  $cpu = @{}; $priv = 0L; $ws = 0L; $pws = 0L; $n = 0
  $wsp = @{}; Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess, WorkingSetPrivate | ForEach-Object { $wsp[[int]$_.IDProcess] = [long]$_.WorkingSetPrivate }
  foreach ($id in (Get-Tree $root)) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if (-not $p) { continue }
    try { $cpu[$id] = $p.TotalProcessorTime.TotalMilliseconds } catch { continue }
    $priv += $p.PrivateMemorySize64; $ws += $p.WorkingSet64; if ($wsp.ContainsKey($id)) { $pws += $wsp[$id] }; $n++
  }
  [pscustomobject]@{ Cpu = $cpu; Priv = $priv; WS = $ws; PWS = $pws; Count = $n; At = [Diagnostics.Stopwatch]::GetTimestamp() }
}

if (-not (Get-Process -Id $RootPid -ErrorAction SilentlyContinue)) { throw "root pid $RootPid not running" }
Write-Host "[$Label] warmup ${Warmup}s (cores=$cores)"
Start-Sleep -Seconds $Warmup

$rows = @()
for ($r = 1; $r -le $Runs; $r++) {
  $a = Snap $RootPid
  $last = $a; $mem = @(); $deadline = (Get-Date).AddSeconds($Seconds)
  $lastCpu = @{}; foreach ($k in $a.Cpu.Keys) { $lastCpu[$k] = $a.Cpu[$k] }
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Seconds ([Math]::Min($MemEvery, [Math]::Max(1, ($deadline - (Get-Date)).TotalSeconds)))
    $s = Snap $RootPid
    $mem += $s; foreach ($k in $s.Cpu.Keys) { $lastCpu[$k] = $s.Cpu[$k] }; $last = $s
  }
  $elapsedMs = ($last.At - $a.At) * 1000.0 / [Diagnostics.Stopwatch]::Frequency
  $used = 0.0
  foreach ($k in $lastCpu.Keys) { $start = if ($a.Cpu.ContainsKey($k)) { $a.Cpu[$k] } else { 0 }; $used += ($lastCpu[$k] - $start) }
  $row = [pscustomobject]@{
    label = $Label; run = $r; seconds = [Math]::Round($elapsedMs / 1000, 1); procs = $last.Count
    cpu_pct = [Math]::Round($used / ($elapsedMs * $cores) * 100, 2)
    private_mb = [Math]::Round((($mem | Measure-Object Priv -Average).Average) / 1MB, 1)
    ws_mb = [Math]::Round((($mem | Measure-Object WS -Average).Average) / 1MB, 1)
    private_ws_mb = [Math]::Round((($mem | Measure-Object PWS -Average).Average) / 1MB, 1)
    at = (Get-Date).ToString('s')
  }
  $rows += $row
  Write-Host ($row | ConvertTo-Json -Compress)
}

function Stat($xs) { $m = ($xs | Measure-Object -Average).Average; $sd = [Math]::Sqrt((($xs | ForEach-Object { ($_ - $m) * ($_ - $m) }) | Measure-Object -Sum).Sum / [Math]::Max(1, $xs.Count - 1)); '{0:N2} ± {1:N2}' -f $m, $sd }
Write-Host ("[{0}] CPU% {1} | PrivateWS MB {2} | Private(Commit) MB {3} | WS MB {4} | procs {5}" -f $Label, (Stat $rows.cpu_pct), (Stat $rows.private_ws_mb), (Stat $rows.private_mb), (Stat $rows.ws_mb), $rows[-1].procs)
if ($OutCsv) { $rows | Export-Csv -Path $OutCsv -Append -NoTypeInformation -Encoding UTF8 }
