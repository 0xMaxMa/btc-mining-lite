# Windows helper for make solo, make stop and the node guard, called from Cygwin or Git Bash.
# Targets Windows PowerShell 5.1. Paths may use forward slashes (C:/Users/...).
#   extract    -Zip <file> -Dest <dir>                   unpack the Bitcoin Core zip
#   start      -Bitcoind <exe> -Cli <exe> -DataDir <dir> start bitcoind hidden and wait until its RPC answers
#   find       -DataDir <dir>                            print the PIDs of bitcoind.exe using this data directory
#   wait       -Id <pid>                                 wait up to 10 minutes for that bitcoind to exit
#   stop-miner -StateDir <dir>                           stop btc-mining-lite.exe using this state directory
param(
    [Parameter(Mandatory = $true)][string]$Action,
    [string]$Zip,
    [string]$Dest,
    [string]$Bitcoind,
    [string]$Cli,
    [string]$DataDir,
    [string]$StateDir,
    [int]$Id
)

function Get-Key([string]$Path) {
    return $Path.Replace('\', '/').TrimEnd('/').ToLowerInvariant()
}

# Processes with this image name whose command line mentions the path.
function Find-ByPath([string]$Name, [string]$Path) {
    $key = Get-Key $Path
    Get-CimInstance Win32_Process -Filter "Name = '$Name'" |
        Where-Object { $_.CommandLine -and (Get-Key $_.CommandLine).Contains($key) }
}

switch ($Action) {
    'extract' {
        Expand-Archive -LiteralPath $Zip -DestinationPath $Dest -Force -ErrorAction Stop
    }
    'start' {
        # Same settings as on macOS and Linux. Start-Process does not quote arguments, so quote the path here.
        $arguments = @("-datadir=`"$DataDir`"", '-prune=2048', '-dbcache=256', '-par=1', '-listen=0',
            '-disablewallet=1', '-maxconnections=12')
        $node = Start-Process -FilePath $Bitcoind -ArgumentList $arguments -WindowStyle Hidden -PassThru -ErrorAction Stop
        $null = $node.Handle   # keep a handle so ExitCode can be read after the process ends
        try { $node.PriorityClass = 'BelowNormal' } catch { }
        $deadline = (Get-Date).AddMinutes(10)
        while ($true) {
            if ($node.HasExited) {
                [Console]::Error.WriteLine("bitcoind exited with code $($node.ExitCode). See $DataDir/debug.log")
                exit 1
            }
            & $Cli "-datadir=$DataDir" getblockcount *> $null
            if ($LASTEXITCODE -eq 0) { exit 0 }
            if ((Get-Date) -gt $deadline) {
                [Console]::Error.WriteLine("bitcoind (PID $($node.Id)) did not answer within 10 minutes. See $DataDir/debug.log")
                exit 1
            }
            Start-Sleep -Seconds 2
        }
    }
    'find' {
        Find-ByPath 'bitcoind.exe' $DataDir | ForEach-Object { $_.ProcessId }
    }
    'wait' {
        $node = Get-Process -Id $Id -ErrorAction SilentlyContinue
        if ($node -and $node.ProcessName -eq 'bitcoind') {
            if (-not $node.WaitForExit(600000)) {
                [Console]::Error.WriteLine("Bitcoin Core (PID $Id) is still shutting down after 10 minutes. Wait for it before moving the data.")
                exit 1
            }
        }
    }
    'stop-miner' {
        $miners = @(Find-ByPath 'btc-mining-lite.exe' $StateDir)
        foreach ($miner in $miners) { Stop-Process -Id $miner.ProcessId -Force -ErrorAction SilentlyContinue }
        Write-Output $miners.Count
    }
    default {
        [Console]::Error.WriteLine("unknown action: $Action")
        exit 2
    }
}
