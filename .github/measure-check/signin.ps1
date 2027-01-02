param([string]$Exe)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class S {
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, string l);
 [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int i);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
'@
$z = [IntPtr]::Zero
$app = Start-Process $Exe -PassThru
Start-Sleep 5
$h = [S]::FindWindowExW($z, $z, 'FynviWindow', [NullString]::Value)
$edits = @(); $e = $z
while (($e = [S]::FindWindowExW($h, $e, 'EDIT', [NullString]::Value)) -ne $z) { $edits += $e }
$pw = 0..($edits.Count-1) | Where-Object { [S]::GetWindowLongW($edits[$_], -16) -band 0x20 }
Write-Host "edits $($edits.Count), password at $pw"
# Children are listed in creation order (password is third) or reversed (second of four).
$order = if ($pw -eq 2) { 0, 1, 2 } else { 3, 2, 1 }
foreach ($i in 0..2) { $null = [S]::SendMessageW($edits[$order[$i]], 12, $z, ('http://127.0.0.1:8096', 'name', 'mock')[$i]) }
$null = [S]::PostMessageW($h, 0x100, [IntPtr]13, $z)
Start-Sleep 10
$null = [S]::PostMessageW($h, 0x10, $z, $z)
if (!$app.WaitForExit(15000)) { $app.Kill(); throw 'did not close' }
Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Fynvi') | Select-Object Name, Length
if (!(Test-Path (Join-Path $env:LOCALAPPDATA 'Fynvi\session.bin'))) { throw 'not signed in' }
