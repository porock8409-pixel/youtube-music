# 포터블 zip 만들기: rust-lite/dist/YouTubeMusicLite-<ver>-<commit>-win-x64.zip
# 미리 `cargo build --release` 해 둔 exe를 쓴다(이 스크립트는 빌드하지 않음). 배포(복사)는 하지 않는다.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$ver = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$commit = (git -C $root rev-parse --short HEAD).Trim()
$name = "YouTubeMusicLite-$ver-$commit-win-x64"
$stage = Join-Path $root "dist\$name"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item "$root\target\release\ytmusic-lite.exe" "$stage\YouTubeMusicLite.exe"
$readme = (Get-Content -Raw -Encoding UTF8 "$PSScriptRoot\README.txt").Replace('__VERSION__', $ver).Replace('__COMMIT__', $commit).Replace('__DATE__', (Get-Date -Format 'yyyy-MM-dd'))
$readme = $readme -replace "`r?`n", "`r`n"
[IO.File]::WriteAllText("$stage\README.txt", $readme, (New-Object Text.UTF8Encoding $true))
$zip = Join-Path $root "dist\$name.zip"
Remove-Item -Force $zip -ErrorAction SilentlyContinue
Compress-Archive -Path "$stage\*" -DestinationPath $zip
Get-Item $zip | Select-Object FullName, Length
(Get-FileHash -Algorithm SHA256 $zip).Hash
