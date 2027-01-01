param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath,
    [int]$DurationMinutes = 60,
    [int]$SampleSeconds = 60,
    [string]$OutCsv = "aether_mem_hour.csv",
    [string]$LogPath = "aether_mem_diag.log"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ExePath)) {
    throw "Executable not found: $ExePath"
}

$env:PHX_MEM_DIAG = "1"
$env:PHX_TIMINGS = "1"

$stdoutLog = "$LogPath.out"
$proc = Start-Process -FilePath $ExePath -PassThru -RedirectStandardOutput $stdoutLog -RedirectStandardError $LogPath

Write-Host "Started Aether PID=$($proc.Id), logging diag to $LogPath and CSV to $OutCsv"
"timestamp,elapsed_s,private_ws_mib,working_set_mib,commit_mib,threads" | Out-File -FilePath $OutCsv -Encoding utf8

$start = Get-Date
$samples = @()

function Sample-Process([double]$elapsedSec) {
    $proc.Refresh()
    if ($proc.HasExited) { return $null }
    $privWsBytes = $null
    try {
        $counter = Get-Counter "\Process($($proc.ProcessName))\Working Set - Private" -ErrorAction Stop
        $privWsBytes = $counter.CounterSamples[0].CookedValue
    } catch {
        $privWsBytes = $proc.PrivateMemorySize64
    }
    $privWsMib = [math]::Round($privWsBytes / 1MB, 2)
    $wsMib = [math]::Round($proc.WorkingSet64 / 1MB, 2)
    $commitMib = [math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
    $threads = $proc.Threads.Count
    $ts = (Get-Date).ToString("o")
    "$ts,$([math]::Round($elapsedSec, 1)),$privWsMib,$wsMib,$commitMib,$threads" | Out-File -FilePath $OutCsv -Append -Encoding utf8
    Write-Host ("t={0,5:N0}s  PrivateWS={1,6:N2} MiB  WS={2,6:N2} MiB  Commit={3,6:N2} MiB  Threads={4}" -f $elapsedSec, $privWsMib, $wsMib, $commitMib, $threads)
    return $privWsMib
}

Start-Sleep -Seconds 30
$s0 = Sample-Process ((Get-Date) - $start).TotalSeconds
if ($null -ne $s0) { $samples += $s0 }

$deadline = $start.AddMinutes($DurationMinutes)
while ((Get-Date) -lt $deadline) {
    Start-Sleep -Seconds $SampleSeconds
    $s = Sample-Process ((Get-Date) - $start).TotalSeconds
    if ($null -eq $s) {
        Write-Host "Process exited early."
        break
    }
    $samples += $s
}

if ($samples.Count -gt 0) {
    $sorted = $samples | Sort-Object
    $min = $sorted[0]
    $max = $sorted[$sorted.Count - 1]
    $mid = $sorted[[int](($sorted.Count - 1) / 2)]
    $last = $samples[$samples.Count - 1]
    Write-Host ""
    Write-Host "=== PrivateWS Summary ($($samples.Count) samples) ==="
    Write-Host "Startup (30s): $($samples[0]) MiB"
    Write-Host "Min: $min MiB | Median: $mid MiB | Max: $max MiB | Final: $last MiB"
}

if (Test-Path $LogPath) {
    $diagLines = Select-String -Path $LogPath -Pattern "PHX_MEM_DIAG"
    if ($diagLines) {
        Write-Host ""
        Write-Host "=== Last PHX_MEM_DIAG entries ==="
        $diagLines | Select-Object -Last 5 | ForEach-Object { Write-Host $_.Line }
    }
    $timingLines = Select-String -Path $LogPath -Pattern "PHX_TIMINGS|messages_cache|channel"
    if ($timingLines) {
        Write-Host ""
        Write-Host "=== Channel / Timing samples (last 10) ==="
        $timingLines | Select-Object -Last 10 | ForEach-Object { Write-Host $_.Line }
    }
}
