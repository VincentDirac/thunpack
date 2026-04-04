param (
    [Parameter(Mandatory=$true, HelpMessage="Path to the game directory containing thXX.exe")]
    [ValidateScript({Test-Path $_ -PathType Container})]
    [string]$GameDir,

    [switch]$Yes,
    [switch]$DryRun,
    [switch]$Detailed,
    [string]$LogFile = "$PSScriptRoot\unpack.log"
)

$ToolDir = $PSScriptRoot
$Workspace = Join-Path $ToolDir "data"
$Interactive = -not $Yes

# 初始化日志
$timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
"[$timestamp] Starting unpack process (GameDir: $GameDir, DryRun: $DryRun)" | Out-File $LogFile -Encoding UTF8

if ($Detailed) { Write-Host "Initializing workspace..." }
if (-not (Test-Path $Workspace)) {
    New-Item -ItemType Directory -Path $Workspace -Force | Out-Null
    "[$timestamp] Created workspace: $Workspace" | Out-File $LogFile -Append
}

# 检查工具
function Test-Tools {
    if ($Detailed) { Write-Host "Checking required tools..." }
    $tools = @(
        @{Name="thanm.exe"; Path=(Join-Path $ToolDir "thtk\thanm.exe")},
        @{Name="thdat.exe"; Path=(Join-Path $ToolDir "thtk\thdat.exe")},
        @{Name="thmsg.exe"; Path=(Join-Path $ToolDir "thtk\thmsg.exe")},
        @{Name="thecl.exe"; Path=(Join-Path $ToolDir "thtk\thecl.exe")}
    )
    foreach ($tool in $tools) {
        if (-not (Test-Path $tool.Path)) {
            $errorMsg = "Required tool not found: $($tool.Name) at $($tool.Path)"
            $errorMsg | Out-File $LogFile -Append
            throw $errorMsg
        }
    }

    # 检查可选工具
    $pixiAvailable = $null -ne (Get-Command pixi -ErrorAction SilentlyContinue)
    $ffmpegAvailable = $null -ne (Get-Command ffmpeg -ErrorAction SilentlyContinue)

    if (-not $pixiAvailable) {
        "[WARN] pixi not found. Using system Python." | Out-File $LogFile -Append
        if ($Detailed) { Write-Warning "pixi not found. Using system Python." }
    }
    if (-not $ffmpegAvailable) {
        "[WARN] ffmpeg not found. MP3 conversion will be skipped." | Out-File $LogFile -Append
        if ($Detailed) { Write-Warning "ffmpeg not found. MP3 conversion will be skipped." }
    }

    return @{Pixi=$pixiAvailable; FFmpeg=$ffmpegAvailable}
}

# 版本检测
function Get-THVersion {
    if ($Detailed) { Write-Host "Detecting TH version..." }
    try {
        $exeFiles = Get-ChildItem -Path $GameDir -Filter "th*.exe" -File -ErrorAction Stop
        if ($exeFiles.Count -eq 0) {
            throw "No th*.exe files found in $GameDir"
        }

        $candidates = @()
        foreach ($file in $exeFiles) {
            $name = $file.BaseName
            if ($name -match "^th(\d{2,3})(tr)?$") {
                $verString = $matches[1]
                $ver = [int]$verString
                $trial = if ($matches[2]) { $true } else { $false }
                $candidates += @{ Version = $ver; VersionString = $verString; Trial = $trial; File = $file.FullName }
            }
        }

        if ($candidates.Count -eq 0) {
            throw "No valid TH version files found. Files found: $($exeFiles.Name -join ', ')"
        } elseif ($candidates.Count -eq 1) {
            return @{ Version = $candidates[0].VersionString; Trial = $candidates[0].Trial }
        } else {
            # 按版本号排序，选择最新的
            $sorted = $candidates | Sort-Object -Property Version -Descending
            if ($Detailed) {
                Write-Host "Multiple versions found:"
                $sorted | ForEach-Object {
                    $type = if ($_.Trial) { 'trial' } else { 'formal' }
                    Write-Host "  TH$($_.VersionString) ($type)"
                }
            }
            return @{ Version = $sorted[0].VersionString; Trial = $sorted[0].Trial }
        }
    } catch {
        $errorMsg = "Version detection failed: $_"
        $errorMsg | Out-File $LogFile -Append
        throw $errorMsg
    }
}

# 交互询问
function Confirm-YesNo {
    param ([string]$Question, [string]$Default = "y")
    if (-not $Interactive) { return $true }
    $response = Read-Host "$Question [$Default]"
    if ($response -eq "") { $response = $Default }
    return $response -eq "y"
}

try {
    $toolsStatus = Test-Tools
    $versionInfo = Get-THVersion
    $THVER = $versionInfo.Version
    $IS_TRIAL = $versionInfo.Trial

    if ($IS_TRIAL) {
        $DAT = "th${THVER}tr.dat"
        $BGMDAT = "thbgm_tr.dat"
        $BGMFMT = "thbgm_tr.fmt"
        $MUSICCMT = "musiccmt_tr.txt"
    } else {
        $DAT = "th${THVER}.dat"
        $BGMDAT = "thbgm.dat"
        $BGMFMT = "thbgm.fmt"
        $MUSICCMT = "musiccmt.txt"
    }

    $timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
    $type = if ($IS_TRIAL) { 'trial' } else { 'formal' }
    "[INFO] Detected TH$THVER ($type) in $GameDir" | Out-File $LogFile -Append
    if ($Detailed) { Write-Host "Detected TH$THVER ($type) in $GameDir" }

    # 执行步骤
    $steps = @(
        @{ Name = "Unpack DAT"; Action = {
            $datPath = Join-Path $GameDir $DAT
            if (-not $DryRun) {
                if (-not (Test-Path $datPath)) { throw "DAT file not found: $datPath" }
            }
            $command = "$(Join-Path $ToolDir "thtk\thdat.exe") -x $THVER $datPath -C $Workspace"
            if ($DryRun) {
                Write-Host "[DRY RUN] Command: $command"
            } else {
                & (Join-Path $ToolDir "thtk\thdat.exe") -x $THVER $datPath -C $Workspace
            }
        } },
        @{ Name = "Unpack ANM"; Action = {
            $anmDir = Join-Path $ToolDir "anm"
            if (-not (Test-Path $anmDir)) { New-Item -ItemType Directory -Path $anmDir -Force | Out-Null }
            Push-Location $anmDir
            try {
                Get-ChildItem -Path $Workspace -Filter "*.anm" -Recurse | ForEach-Object {
                    & (Join-Path $ToolDir "thtk\thanm.exe") -x $THVER $_.FullName -ouuv
                    & (Join-Path $ToolDir "thtk\thanm.exe") -l $THVER -ouv -m anmmap $_.FullName >> "anm.txt"
                }
            } finally { Pop-Location }
        } },
        @{ Name = "Unpack MSG"; Action = {
            $msgDir = Join-Path $ToolDir "msg"
            if (-not (Test-Path $msgDir)) { New-Item -ItemType Directory -Path $msgDir -Force | Out-Null }
            Get-ChildItem -Path $Workspace -Filter "pl*.msg" -Recurse | ForEach-Object {
                & (Join-Path $ToolDir "thtk\thmsg.exe") -d $THVER $_.FullName (Join-Path $msgDir "$($_.BaseName).txt")
            }
            Get-ChildItem -Path $Workspace -Filter "st*.msg" -Recurse | ForEach-Object {
                & (Join-Path $ToolDir "thtk\thmsg.exe") -d $THVER $_.FullName (Join-Path $msgDir "$($_.BaseName).txt")
            }
            Get-ChildItem -Path $Workspace -Filter "msg*.msg" -Recurse | ForEach-Object {
                & (Join-Path $ToolDir "thtk\thmsg.exe") -d $THVER $_.FullName (Join-Path $msgDir "$($_.BaseName).txt")
            }
            Get-ChildItem -Path $Workspace -Filter "msg*.dat" -Recurse | ForEach-Object {
                & (Join-Path $ToolDir "thtk\thmsg.exe") -d $THVER $_.FullName (Join-Path $msgDir "$($_.BaseName).txt")
            }
            Get-ChildItem -Path $Workspace -Filter "e*.msg" -Recurse | ForEach-Object {
                & (Join-Path $ToolDir "thtk\thmsg.exe") -e -d $THVER $_.FullName (Join-Path $msgDir "$($_.BaseName).txt")
            }
        } },
        @{ Name = "Unpack ECL"; Action = {
            $eclDir = Join-Path $ToolDir "ecl"
            if (-not (Test-Path $eclDir)) { New-Item -ItemType Directory -Path $eclDir -Force | Out-Null }
            Get-ChildItem -Path $Workspace -Filter "*.ecl" -Recurse | ForEach-Object {
                & (Join-Path $ToolDir "thtk\thecl.exe") -d $THVER $_.FullName -rxj (Join-Path $eclDir "$($_.BaseName).txt")
            }
        } },
        @{ Name = "Convert Encoding"; Action = {
            if ($toolsStatus.Pixi) {
                & pixi run python (Join-Path $ToolDir "shift_jis_to_utf-8.py")
            } else {
                & python (Join-Path $ToolDir "shift_jis_to_utf-8.py")
            }
        } },
        @{ Name = "Unpack BGM"; Action = {
            $bgmDir = Join-Path $ToolDir "bgm"
            if (-not (Test-Path $bgmDir)) { New-Item -ItemType Directory -Path $bgmDir -Force | Out-Null }
            Push-Location $bgmDir
            try {
                $bgmFmtPath = Join-Path $Workspace $BGMFMT
                $bgmDatPath = Join-Path $GameDir $BGMDAT
                if (-not (Test-Path $bgmFmtPath)) { throw "BGM format file not found: $bgmFmtPath" }
                if (-not (Test-Path $bgmDatPath)) { throw "BGM data file not found: $bgmDatPath" }

                if ($toolsStatus.Pixi) {
                    & pixi run python (Join-Path $ToolDir "thbgm.py") -f $bgmFmtPath -d $bgmDatPath -lWI -L 2
                    & pixi run python (Join-Path $ToolDir "transBFA.py") -c (Join-Path $Workspace $MUSICCMT) -d $bgmDir
                } else {
                    & python (Join-Path $ToolDir "thbgm.py") -f $bgmFmtPath -d $bgmDatPath -lWI -L 2
                    & python (Join-Path $ToolDir "transBFA.py") -c (Join-Path $Workspace $MUSICCMT) -d $bgmDir
                }
            } finally { Pop-Location }
        } },
        @{ Name = "Convert to MP3"; Action = {
            if (-not $toolsStatus.FFmpeg) { throw "ffmpeg not available for MP3 conversion" }
            Push-Location (Join-Path $ToolDir "bgm")
            try {
                if (-not (Test-Path "mp3")) { New-Item -ItemType Directory -Path "mp3" -Force | Out-Null }
                Get-ChildItem -Filter "*.wav" | ForEach-Object {
                    $output = Join-Path "mp3" "$($_.BaseName).mp3"
                    if ($toolsStatus.Pixi) {
                        & pixi run ffmpeg -i $_.Name -c:a libmp3lame -b:a 320k $output
                    } else {
                        & ffmpeg -i $_.Name -c:a libmp3lame -b:a 320k $output
                    }
                }
            } finally { Pop-Location }
        } },
        @{ Name = "Generate Dialogue"; Action = {
            if ($toolsStatus.Pixi) {
                & pixi run python (Join-Path $ToolDir "transDialogue.py") --thver $THVER
            } else {
                & python (Join-Path $ToolDir "transDialogue.py") --thver $THVER
            }
        } }
    )

    foreach ($step in $steps) {
        if (Confirm-YesNo "Do you want to $($step.Name)?" "y") {
            if ($Detailed) { Write-Host "Starting: $($step.Name)" }
            if ($DryRun) {
                Write-Host "[DRY RUN] Would execute: $($step.Name)"
            } else {
                try {
                    & $step.Action
                    $timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
                    "[INFO] Completed: $($step.Name)" | Out-File $LogFile -Append
                    if ($Verbose) { Write-Host "Completed: $($step.Name)" }
                } catch {
                    $timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
                    $errorMsg = "[ERROR] Failed: $($step.Name) - $_"
                    $errorMsg | Out-File $LogFile -Append
                    Write-Error $errorMsg
                    if (-not $Yes) {
                        $continue = Confirm-YesNo "Continue with next step?" "y"
                        if (-not $continue) { break }
                    }
                }
            }
        }
    }

    $timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
    "[INFO] All done. Check $LogFile for details." | Out-File $LogFile -Append
    Write-Host "All done. Check $LogFile for details."

} catch {
    $timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
    $errorMsg = "[ERROR] Script failed: $_"
    $errorMsg | Out-File $LogFile -Append
    Write-Error $errorMsg
    exit 1
}