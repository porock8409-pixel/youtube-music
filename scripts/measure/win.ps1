# 측정 보조: 앱의 최상위 창을 사용자 조작처럼 최소화/표시한다.
#   powershell -File win.ps1 -ProcName ytmusic-lite -Title "YouTube Music Lite" -Action minimize|show|list
# minimize = WM_SYSCOMMAND/SC_MINIMIZE (최소화 버튼과 같은 메시지 → 앱의 최소화 처리(트레이로 숨김)가 그대로 돈다)
# show     = ShowWindow(SW_SHOWNORMAL) + SetWindowPos (숨긴 창도 표시, 같은 크기로)
param(
  [Parameter(Mandatory)] [string] $ProcName,
  [string] $Title = '',
  [ValidateSet('minimize', 'show', 'list')] [string] $Action = 'list',
  [int] $Width = 1280, [int] $Height = 720
)
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public static class W {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  public static List<IntPtr> Find(HashSet<uint> pids) {
    var r = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (pids.Contains(p)) r.Add(h); return true; }, IntPtr.Zero);
    return r;
  }
  public static string Text(IntPtr h) { var s = new StringBuilder(256); GetWindowText(h, s, 256); return s.ToString(); }
}
"@
$pids = New-Object 'System.Collections.Generic.HashSet[uint32]'
Get-Process -Name $ProcName -ErrorAction SilentlyContinue | ForEach-Object { [void]$pids.Add([uint32]$_.Id) }
$wins = [W]::Find($pids) | Where-Object { $t = [W]::Text($_); $t -ne '' -and ($Title -eq '' -or $t -eq $Title) }
if ($Action -eq 'list') {
  $wins | ForEach-Object { '{0} "{1}" visible={2} iconic={3}' -f $_, [W]::Text($_), [W]::IsWindowVisible($_), [W]::IsIconic($_) }
  exit 0
}
$h = $wins | Select-Object -First 1
if (-not $h) { Write-Error "window not found ($ProcName / $Title)"; exit 1 }
if ($Action -eq 'minimize') {
  [void][W]::PostMessage($h, 0x0112, [IntPtr]0xF020, [IntPtr]0)   # WM_SYSCOMMAND, SC_MINIMIZE
} else {
  [void][W]::ShowWindow($h, 1)                                     # SW_SHOWNORMAL
  if ($Width -gt 0) { [void][W]::SetWindowPos($h, [IntPtr]::Zero, 100, 100, $Width, $Height, 0x0040) } # SWP_SHOWWINDOW
  else { [void][W]::SetWindowPos($h, [IntPtr]::Zero, 100, 100, 0, 0, 0x0041) }                          # + SWP_NOSIZE
}
'{0} "{1}" -> {2}' -f $h, [W]::Text($h), $Action
