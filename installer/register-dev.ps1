# Points Chrome and Firefox at the debug build's host. -Undo gives them back to the installed app.
param([switch]$Undo)
$ErrorActionPreference = 'Stop'

$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sarout'
$installed = (Get-ItemProperty $uninstall -ErrorAction SilentlyContinue).InstallLocation
$dir = if ($Undo) { "$installed".Trim('"') } else { Join-Path (Split-Path $PSScriptRoot) 'target\debug' }
if (-not $Undo -and -not (Test-Path "$dir\sarout-host.exe")) {
    throw 'Build first: cargo build -p sarout-host -p sarout-desktop'
}

$keys = @{
    chrome  = 'HKCU:\Software\Google\Chrome\NativeMessagingHosts\com.sarout.host'
    firefox = 'HKCU:\Software\Mozilla\NativeMessagingHosts\com.sarout.host'
}
foreach ($browser in $keys.Keys) {
    $manifest = "$dir\com.sarout.host.$browser.json"
    if ($dir -and (Test-Path $manifest)) {
        New-Item -Force $keys[$browser] -Value $manifest | Out-Null
        "$browser -> $manifest"
    } elseif ($Undo) {
        if (Test-Path $keys[$browser]) { Remove-Item $keys[$browser] }
        "$browser -> not registered"
    } else {
        throw "missing $manifest"
    }
}
