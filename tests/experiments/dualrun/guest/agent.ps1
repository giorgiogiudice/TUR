# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# TUR dualrun test agent. Test instrumentation, written by TUR, installed in
# the evaluation Windows by Setup's first-logon command (guest/setup.cmd).
# It runs in the signed-in user's session, started by a scheduled task at
# logon, and speaks only on the first serial port: one JSON object per line,
# each line starting with @@DR@@. The host sends a PowerShell script
# (base64) and gets its output back (base64). It listens on no network port.
#
# A serial port is used because Windows has its driver built in. If the port
# cannot be opened the agent tries again, ever more slowly, for about two
# minutes, then ends: on a computer without that port it finds no host and
# does nothing more. It writes what happened to it, and nothing else, to
# C:\dualrun\agent.log (run 51222898415: the agent of a running Windows never
# spoke, and nothing said why).

$prefix = '@@DR@@'
$logFile = 'C:\dualrun\agent.log'

function Note([string]$text) {
    try {
        if ((Test-Path $logFile) -and (Get-Item $logFile).Length -gt 200KB) { Remove-Item $logFile -Force }
        Add-Content -Path $logFile -Encoding ASCII -Value ((Get-Date).ToUniversalTime().ToString('o') + " pid $PID " + $text)
    } catch { }
}

# The open port, or $null after the last try. Waits between tries: 1, 2, 4, 8, 15, 30, 30, 30 seconds.
function Open-Port {
    foreach ($pause in 1, 2, 4, 8, 15, 30, 30, 30, 0) {
        $new = $null
        try {
            $new = New-Object System.IO.Ports.SerialPort 'COM1', 115200, ([System.IO.Ports.Parity]::None), 8, ([System.IO.Ports.StopBits]::One)
            $new.ReadBufferSize = 4194304
            $new.WriteBufferSize = 1048576
            $new.ReadTimeout = 3000
            $new.WriteTimeout = 120000
            $new.NewLine = "`n"
            $new.Encoding = [System.Text.Encoding]::ASCII
            $new.DtrEnable = $true
            $new.RtsEnable = $true
            $new.Open()
            Note 'the serial port is open'
            return $new
        } catch {
            Note "the serial port did not open: $($_.Exception.Message)"
            if ($new) { try { $new.Dispose() } catch { } }
        }
        if ($pause) { Start-Sleep -Seconds $pause }
    }
    return $null
}

Note 'started'
$port = Open-Port
if ($null -eq $port) {
    Note 'ends: the serial port could not be opened'
    exit 0
}
$ErrorActionPreference = 'Continue'

function Send-Line($object) {
    $port.WriteLine($prefix + ($object | ConvertTo-Json -Compress -Depth 8))
}

function To-Base64([string]$text) {
    [Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes($text))
}

$os = Get-CimInstance Win32_OperatingSystem
$hello = @{
    ev      = 'hello'
    boot    = $os.LastBootUpTime.ToUniversalTime().ToString('o')
    started = (Get-Date).ToUniversalTime().ToString('o')
    user    = $env:USERNAME
    session = [System.Diagnostics.Process]::GetCurrentProcess().SessionId
    pid     = $PID
}
$heard = $false
$helloFailed = $false
$portErrors = 0
while ($true) {
    if (-not $heard) {
        $hello.now = (Get-Date).ToUniversalTime().ToString('o')
        try { Send-Line $hello } catch {
            if (-not $helloFailed) { Note "the first line was not sent: $($_.Exception.Message)" }
            $helloFailed = $true
        }
    }
    try {
        $line = $port.ReadLine()
        $portErrors = 0
    } catch [System.TimeoutException] {
        continue
    } catch {
        # Not a timeout: the port itself. After five in a row it is closed and opened again.
        $portErrors++
        if ($portErrors -eq 1) { Note "reading failed: $($_.Exception.Message)" }
        Start-Sleep -Seconds 1
        if ($portErrors -ge 5) {
            try { $port.Dispose() } catch { }
            $port = Open-Port
            if ($null -eq $port) {
                Note 'ends: the serial port could not be opened again'
                exit 0
            }
            $portErrors = 0
        }
        continue
    }
    $at = $line.IndexOf($prefix)
    if ($at -lt 0) { continue }
    try { $request = $line.Substring($at + $prefix.Length) | ConvertFrom-Json } catch { continue }
    if (-not $heard) { Note 'heard the host' }
    $heard = $true
    $reply = @{ id = $request.id; ok = $true; out = '' }
    try {
        $script = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($request.b64))
        $items = & ([scriptblock]::Create($script)) 2>&1
        $text = ($items | ForEach-Object {
                if ($_ -is [string]) { $_ } else { ($_ | Out-String -Width 4000).TrimEnd() }
            }) -join "`n"
        $reply.out = To-Base64 $text
    } catch {
        $reply.ok = $false
        $reply.out = To-Base64 (($_ | Out-String -Width 4000))
    }
    try { Send-Line $reply } catch { Note "an answer was not sent: $($_.Exception.Message)" }
}
