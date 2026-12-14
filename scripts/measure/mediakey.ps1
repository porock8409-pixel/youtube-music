# 하드웨어 미디어 키 입력 흉내: -Key playpause|next|prev
param([ValidateSet('playpause','next','prev')] [string] $Key = 'playpause')
Add-Type 'using System.Runtime.InteropServices; public static class K { [DllImport("user32.dll")] public static extern void keybd_event(byte v, byte s, uint f, System.UIntPtr e); }'
$vk = @{ playpause = 0xB3; next = 0xB0; prev = 0xB1 }[$Key]
[K]::keybd_event([byte]$vk, 0, 1, [UIntPtr]::Zero); [K]::keybd_event([byte]$vk, 0, 3, [UIntPtr]::Zero)
