# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# TUR dualrun test agent. Test instrumentation, written by TUR, installed in
# the evaluation Windows by Setup's first-logon command (guest/setup.cmd).
# It runs in the signed-in user's session, started by a scheduled task at
# logon, and speaks only on a serial port: one JSON object per line,
# each line starting with @@DR@@. The host sends a PowerShell script
# (base64) and gets its output back (base64). It listens on no network port.
#
# A serial port is used because Windows has its driver built in. If the port
# cannot be opened the agent tries again, ever more slowly, for about two
# minutes, then ends: on a computer without that port it finds no host and
# does nothing more. It writes what happened to it, and nothing else, to
# C:\dualrun\agent.log (run 51222898415: the agent of a running Windows never
# spoke, and nothing said why).
#
# A line that cannot be written (run 51242775389, twice after a resume from
# hibernation: the port took no data for 120 s and the agent stayed mute): the
# port is closed and opened again, after 1, 2, 4, 8, 16, then every 30 seconds,
# and the line is sent once more.
#
# If the computer has a second serial port, this script starts itself once
# more for that port, as a process of its own with its own log
# (agent-COM2.log): the host asks there when the first port stays silent. That
# process opens its port afresh whenever the clock has jumped, which is what a
# resume from hibernation looks like from inside.

param([string]$PortName = 'COM1')

$prefix = '@@DR@@'
$logFile = 'C:\dualrun\agent.log'
if ($PortName -ne 'COM1') { $logFile = "C:\dualrun\agent-$PortName.log" }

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
            $new = New-Object System.IO.Ports.SerialPort $PortName, 115200, ([System.IO.Ports.Parity]::None), 8, ([System.IO.Ports.StopBits]::One)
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

Note "started for $PortName"
if ($PortName -eq 'COM1') {
    try {
        if ([System.IO.Ports.SerialPort]::GetPortNames() -contains 'COM2') {
            Start-Process -FilePath 'powershell.exe' -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\dualrun\agent.ps1', '-PortName', 'COM2'
            Note 'a second process was started for COM2'
        }
    } catch { Note "no second process: $($_.Exception.Message)" }
}
$port = Open-Port
if ($null -eq $port) {
    Note 'ends: the serial port could not be opened'
    exit 0
}
$ErrorActionPreference = 'Continue'

$writeFailures = 0

# Closes the port and opens it again. What waits to be written is thrown away first, because closing would wait for it.
function Reset-Port([string]$why) {
    Note "the serial port is closed and opened again: $why"
    try { $script:port.DiscardOutBuffer() } catch { }
    try { $script:port.Dispose() } catch { Note "closing it failed: $($_.Exception.Message)" }
    $script:port = Open-Port
    if ($null -eq $script:port) {
        Note 'ends: the serial port could not be opened again'
        exit 0
    }
}

# One line, tried twice. The limit is 20 s and a second for every 4000 characters.
function Send-Line($object, [string]$what) {
    $text = $prefix + ($object | ConvertTo-Json -Compress -Depth 8)
    foreach ($try in 1, 2) {
        try {
            $script:port.WriteTimeout = 20000 + [int]($text.Length / 4)
            $script:port.WriteLine($text)
            if ($script:writeFailures -gt 0) { Note "$what was sent, after $($script:writeFailures) failure(s)" }
            $script:writeFailures = 0
            return
        } catch {
            $script:writeFailures++
            Note "$what was not sent (failure $($script:writeFailures)): $($_.Exception.Message)"
            Start-Sleep -Seconds ([int][Math]::Min(30, [Math]::Pow(2, [Math]::Min(5, $script:writeFailures - 1))))
            Reset-Port 'a write failed'
        }
    }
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
$portErrors = 0
$last = [DateTime]::UtcNow
while ($true) {
    # Only the second process: a round takes at most about 3 seconds, so a longer gap is a resume.
    if ($PortName -ne 'COM1' -and ([DateTime]::UtcNow - $last).TotalSeconds -gt 10) { Reset-Port 'the clock jumped' }
    $last = [DateTime]::UtcNow
    if (-not $heard) {
        $hello.now = (Get-Date).ToUniversalTime().ToString('o')
        Send-Line $hello 'the first line'
        $last = [DateTime]::UtcNow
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
            Reset-Port 'reading failed five times'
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
    Send-Line $reply 'an answer'
    $last = [DateTime]::UtcNow
}
