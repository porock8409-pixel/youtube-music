# 작업 표시줄이 band 6에 남았을 때 다시 band 1로 돌리는 방법 시험 (막대 앱이 할 수 있는 것만)
param([string] $T = 'sfw', [string] $Target = 'zprobe-host')
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class K {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool f);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte v, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern void SwitchToThisWindow(IntPtr h, bool a);
}
"@
$tray = [K]::FindWindow('Shell_TrayWnd', [NullString]::Value); $tgt = [K]::FindWindow([NullString]::Value, $Target); "tgt=$tgt"
switch ($T) {
  'sfw' { "sfw=" + [K]::SetForegroundWindow($tgt) }
  'attach' { $ft = [K]::GetWindowThreadProcessId([K]::GetForegroundWindow(), [IntPtr]::Zero); $me = [K]::GetCurrentThreadId()
    $a = [K]::AttachThreadInput($me, $ft, $true); $r = [K]::SetForegroundWindow($tgt); [void][K]::AttachThreadInput($me, $ft, $false); "attach=$a sfw=$r" }
  'shell' { "sfw(shell)=" + [K]::SetForegroundWindow([K]::GetShellWindow()) }
  'move0' { [K]::mouse_event(1, 0, 0, 0, [IntPtr]::Zero); "sfw=" + [K]::SetForegroundWindow($tgt) }
  'alt' { [K]::keybd_event(0x12, 0, 0, [IntPtr]::Zero); [K]::keybd_event(0x12, 0, 2, [IntPtr]::Zero); "sfw=" + [K]::SetForegroundWindow($tgt) }
  'uia' { Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes; try { [System.Windows.Automation.AutomationElement]::FromHandle($tgt).SetFocus(); 'uia ok' } catch { 'uia err ' + $_ } }
  'switch' { [K]::SwitchToThisWindow($tgt, $true); "switched" }
  'deact' { "post=" + [K]::PostMessage($tray, 0x0006, [IntPtr]0, [IntPtr]0) }   # WM_ACTIVATE WA_INACTIVE
  'tray-topmost' { "swp=" + [K]::SetWindowPos($tray, [IntPtr](-1), 0,0,0,0, 0x13) }
}
