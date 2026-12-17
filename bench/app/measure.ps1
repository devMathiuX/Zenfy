# Starts the built Zenfy app on Windows and reports time to first window and
# idle memory (app + WebView2 processes). Used by .github/workflows/app-bundles.yml.
param([Parameter(Mandatory = $true)][string]$Exe)

$sw = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $Exe -PassThru
$windowMs = $null
while ($sw.ElapsedMilliseconds -lt 20000) {
    $p.Refresh()
    if ($p.MainWindowHandle -ne 0) { $windowMs = $sw.ElapsedMilliseconds; break }
    Start-Sleep -Milliseconds 20
}
Start-Sleep -Seconds 8

# WebView2 processes started for this app have it as an ancestor; on a clean
# runner every msedgewebview2 process belongs to it.
$procs = @(Get-Process -Id $p.Id) + @(Get-Process msedgewebview2 -ErrorAction SilentlyContinue)
$private = ($procs | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
$ws = ($procs | Measure-Object WorkingSet64 -Sum).Sum / 1MB
$p.Refresh()
$appPrivate = $p.PrivateMemorySize64 / 1MB
$cpu1 = ($procs | Measure-Object CPU -Sum).Sum
Start-Sleep -Seconds 5
$procs | ForEach-Object { $_.Refresh() }
$cpu2 = ($procs | Measure-Object CPU -Sum).Sum
$idleCpu = [math]::Round((($cpu2 - $cpu1) / 5) * 100, 2)

"| Launch to window | $windowMs ms |"
"| Idle memory, Zenfy process only, private (budget 60 MB, ADR 0012) | $([math]::Round($appPrivate, 1)) MiB |"
"| Idle memory, private (app + WebView2) | $([math]::Round($private, 1)) MiB |"
"| Idle memory, working set | $([math]::Round($ws, 1)) MiB |"
"| Idle CPU (5 s) | $idleCpu % |"
"| Processes counted | $($procs.Count) |"
Stop-Process -Id $p.Id -Force
