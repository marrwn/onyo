# Run from the project root: powershell -ExecutionPolicy Bypass -File .\reorganize.ps1
$ErrorActionPreference = "Stop"
$src = Join-Path (Get-Location) "crates\app\src"
if (!(Test-Path "$src\timer_view.rs") -or !(Test-Path "$src\shared\paths.rs")) {
    throw "Run from the project root, with shared\paths.rs added and before any earlier run."
}

# old module = new file
$moves = [ordered]@{
    app = "app\mod"; ui = "design\icons"; model = "shared\settings"; history = "services\history"
    timer_view = "features\timer\view"; chime = "features\timer\chime"
    stats_view = "features\stats\view"; settings_view = "features\settings\view"
    friends = "features\friends\view"; rooms = "features\rooms\view"
    discord = "features\discord\presence"
    music = "features\music\view"; lyrics = "features\music\lyrics"
    wallpaper = "features\wallpaper\image"
}
foreach ($old in $moves.Keys) {
    $new = "$src\$($moves[$old]).rs"
    New-Item -ItemType Directory -Force (Split-Path $new) | Out-Null
    Move-Item "$src\$old.rs" $new
}

function Edit($path, $change) {
    $text = [IO.File]::ReadAllText($path)
    [IO.File]::WriteAllText($path, (& $change $text))
}
function Module($dir, $names) {
    $lines = ($names | ForEach-Object { "pub mod $_;" }) -join "`n"
    [IO.File]::WriteAllText("$src\$dir\mod.rs", "$lines`n")
}

Module "design" @("icons")
Module "services" @("history")
Module "shared" @("paths", "settings")
Module "features" @("discord", "friends", "music", "rooms", "settings", "stats", "timer", "wallpaper")
Module "features\timer" @("chime", "view")
Module "features\music" @("lyrics", "view")
Module "features\discord" @("presence")
Module "features\wallpaper" @("image")
foreach ($f in "friends", "rooms", "settings", "stats") { Module "features\$f" @("view") }

# Point every crate:: path at the new location.
Get-ChildItem $src -Recurse -Filter *.rs | ForEach-Object {
    Edit $_.FullName {
        param($text)
        foreach ($old in $moves.Keys) {
            if ($old -eq "app") { continue }
            $new = "crate::" + $moves[$old].Replace("\", "::")
            $text = $text -creplace "crate::$old\b", $new
        }
        $text
    }
}

# The font files are now two folders further away.
Edit "$src\features\settings\view.rs" { param($t) $t.Replace('"../../../assets/', '"../../../../../assets/') }

Edit "$src\main.rs" {
    param($text)
    $gone = (@($moves.Keys) + "assets", "shared") -join "|"
    $text = $text -creplace "(?m)^mod ($gone);\r?\n", ""
    $mods = "mod app;`nmod assets;`nmod design;`nmod features;`nmod services;`nmod shared;`n"
    $text -creplace "(?m)^use gpui_kit", "$mods`nuse gpui_kit"
}
Write-Host "Done. Now run: cargo fmt; cargo check --workspace"
