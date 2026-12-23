# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""PowerShell that the experiment sends to TUR's test agent inside Windows.

Each script only asks Windows what it reports, or does one named thing. The
answers are text and JSON that these scripts produce; no file of Microsoft's
is copied out of the guest.
"""

# What Windows reports about itself. One JSON object on the last line.
FACTS = r'''
$ErrorActionPreference = 'SilentlyContinue'
$os = Get-CimInstance Win32_OperatingSystem
$cs = Get-CimInstance Win32_ComputerSystem
$prod = Get-CimInstance Win32_ComputerSystemProduct
$bios = Get-CimInstance Win32_BIOS
$bb = Get-CimInstance Win32_BaseBoard
$boot = $os.LastBootUpTime
$lic = Get-CimInstance SoftwareLicensingProduct -Filter "ApplicationID='55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL" | Select-Object -First 1
$svc = Get-CimInstance SoftwareLicensingService
$ev = @(Get-WinEvent -FilterHashtable @{LogName='System'; StartTime=$boot} -MaxEvents 5000 | Group-Object ProviderName, Id | Sort-Object Count -Descending | Select-Object -First 90 | ForEach-Object { @{ k=$_.Name; n=$_.Count } })
$spp = @(Get-WinEvent -FilterHashtable @{LogName='Application'; ProviderName='Microsoft-Windows-Security-SPP'; StartTime=$boot} -MaxEvents 300 | Group-Object Id | ForEach-Object { @{ id=$_.Name; n=$_.Count } })
$bt = Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='Microsoft-Windows-Kernel-Boot'; Id=27; StartTime=$boot} -MaxEvents 1
$bad = @(Get-PnpDevice -PresentOnly | Where-Object { $_.Status -ne 'OK' } | ForEach-Object { @{ class="$($_.Class)"; name="$($_.FriendlyName)"; id="$($_.InstanceId)"; problem="$($_.Problem)" } })
$tpm = Get-Tpm
# Every device Windows knows, by instance identifier, with whether it is present now (compared start by
# start by ci/experiment.py: which devices a start added or lost, not only how many).
$present = @{}; Get-PnpDevice -PresentOnly | ForEach-Object { $present["$($_.InstanceId)"] = $true }
$devices = @(Get-PnpDevice | Sort-Object InstanceId | ForEach-Object { $n = "$($_.FriendlyName)"; if ($n.Length -gt 60) { $n = $n.Substring(0, 60) }; @{ id="$($_.InstanceId)"; class="$($_.Class)"; name=$n; present=[bool]$present["$($_.InstanceId)"] } })
$r = [ordered]@{
  caption = $os.Caption; version = $os.Version; build = $os.BuildNumber
  boot = $boot.ToUniversalTime().ToString('o'); now = (Get-Date).ToUniversalTime().ToString('o')
  boot_type = "$($bt.Message)"
  computer = @{ manufacturer=$cs.Manufacturer; model=$cs.Model; hypervisor=$cs.HypervisorPresent; memory_mb=[int]($cs.TotalPhysicalMemory/1MB); cpus=$cs.NumberOfLogicalProcessors }
  product = @{ vendor=$prod.Vendor; name=$prod.Name; uuid=$prod.UUID; serial=$prod.IdentifyingNumber }
  bios = @{ vendor=$bios.Manufacturer; version=$bios.SMBIOSBIOSVersion; serial=$bios.SerialNumber }
  board = @{ manufacturer=$bb.Manufacturer; product=$bb.Product; serial=$bb.SerialNumber }
  licence = @{ name="$($lic.Name)"; description="$($lic.Description)"; status=$lic.LicenseStatus; reason=('0x{0:X8}' -f [uint32]$lic.LicenseStatusReason); grace_minutes=$lic.GracePeriodRemaining; rearms_left=$svc.RemainingWindowsReArmCount; firmware_key_present=[bool]$svc.OA3xOriginalProductKey }
  machine_guid = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Cryptography').MachineGuid
  volumes = @(Get-Volume | ForEach-Object { @{ letter="$($_.DriveLetter)"; label="$($_.FileSystemLabel)"; fs="$($_.FileSystem)"; type="$($_.DriveType)"; size=$_.Size; health="$($_.HealthStatus)" } })
  partitions = @(Get-Partition | ForEach-Object { @{ disk=$_.DiskNumber; number=$_.PartitionNumber; letter="$($_.DriveLetter)".Trim([char]0); type="$($_.Type)"; gpt_type="$($_.GptType)"; guid="$($_.Guid)"; size=$_.Size; offset=$_.Offset } })
  disks = @(Get-Disk | ForEach-Object { @{ number=$_.Number; name="$($_.FriendlyName)"; serial="$($_.SerialNumber)".Trim(); bus="$($_.BusType)"; guid="$($_.Guid)"; style="$($_.PartitionStyle)"; size=$_.Size; health="$($_.HealthStatus)" } })
  boot_drivers = @(Get-CimInstance Win32_SystemDriver -Filter "StartMode='Boot'" | ForEach-Object { $_.Name } | Sort-Object)
  devices_present = @(Get-PnpDevice -PresentOnly).Count
  devices_known = @(Get-PnpDevice).Count
  devices = $devices
  devices_with_problems = $bad
  system_events = $ev
  licensing_events = $spp
  tpm = @{ present=$tpm.TpmPresent; ready=$tpm.TpmReady; owned=$tpm.TpmOwned; maker="$($tpm.ManufacturerIdTxt)"; version="$($tpm.ManufacturerVersion)" }
  secure_boot = "$(try { Confirm-SecureBootUEFI -ErrorAction Stop } catch { 'not available' })"
  power = @{ sleep_states=((powercfg /a) -join ' | '); fast_startup=(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power').HiberbootEnabled; hibernate_enabled=(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Power').HibernateEnabled }
  firmware = @{ boot_device="$((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control').FirmwareBootDevice)"; system_boot_device="$((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control').SystemBootDevice)" }
  memory = @{ total_visible_kb=$os.TotalVisibleMemorySize; free_kb=$os.FreePhysicalMemory }
}
$r | ConvertTo-Json -Depth 6 -Compress
'''

# Windows' own boot timing records, newest first.
BOOT_TIMES = r'''
$ErrorActionPreference = 'SilentlyContinue'
$rows = @(Get-WinEvent -LogName 'Microsoft-Windows-Diagnostics-Performance/Operational' -FilterXPath '*[System[EventID=100]]' -MaxEvents 60 | ForEach-Object {
  $x = [xml]$_.ToXml(); $d = @{}
  foreach ($n in $x.Event.EventData.Data) { $d[$n.Name] = $n.'#text' }
  @{ time=$_.TimeCreated.ToUniversalTime().ToString('o'); boot_ms=$d.BootTime; main_ms=$d.MainPathBootTime; post_ms=$d.BootPostBootTime; start=$d.BootStartTime }
})
ConvertTo-Json -InputObject $rows -Depth 4 -Compress
'''

# Windows' own record of how its recent starts ended, across starts (FACTS looks only at the current
# one). Run in every start, so that each start says how the one before it ended; and in the start
# that follows an unexpected restart, before anything else is asked. The events, chosen from
# Microsoft's public documentation of unexpected shutdowns and restarts ("Windows Kernel event ID 41
# error", "Troubleshoot unexpected restarts or shutdowns", the Event Log and User32 event
# references):
#   User32 1074          a process asked for a restart or power off: which process, on whose behalf,
#                        the reason and the type ("restart", "power off")
#   User32 1076          the reason someone gave afterwards for an unexpected shutdown
#   EventLog 6005, 6006  the event log service started (a start) / stopped (a clean shutdown)
#   EventLog 6008        the previous shutdown was unexpected
#   EventLog 6009        the system's version, written at every start
#   Kernel-General 12/13 the system started / is shutting down, with the time
#   Kernel-Power 41      the system restarted without shutting down cleanly first
#   Kernel-Power 42/107  the system entered sleep or hibernation / resumed from it
#   Kernel-Power 109     the kernel's power manager began a shutdown transition
#   WER-SystemErrorReporting 1001 (source BugCheck)  the computer restarted after a stop error
#   Kernel-Boot 20, 27   the last shutdown's and boot's success, and the boot type (0 a full start,
#                        1 from Fast Startup, 2 a resume from hibernation); these two are named
#                        after the provider's own event texts, not a Microsoft article
# and anything from the evaluation's licence monitor (provider name matched loosely: 'WLMS'; an
# expired evaluation is commonly said to shut itself down or restart periodically, and run
# 48592965021's Windows showed "Windows License is expired"). Also: whether Windows restarts by
# itself after a stop error, and how many crash dumps there are (counted, never copied).
END_REASONS = r'''
$ErrorActionPreference = 'SilentlyContinue'
$since = (Get-Date).AddHours(-12)
$wanted = [ordered]@{ 'User32'=@(1074,1076); 'EventLog'=@(6005,6006,6008,6009); 'Microsoft-Windows-Kernel-General'=@(12,13); 'Microsoft-Windows-Kernel-Power'=@(41,42,107,109); 'Microsoft-Windows-WER-SystemErrorReporting'=@(1001); 'Microsoft-Windows-Kernel-Boot'=@(20,27) }
$rows = @()
foreach ($p in $wanted.Keys) { $rows += @(Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName=$p; Id=$wanted[$p]; StartTime=$since} -MaxEvents 40) }
$rows += @(Get-WinEvent -FilterHashtable @{LogName='System'; StartTime=$since} -MaxEvents 4000 | Where-Object { $_.ProviderName -match 'WLMS' } | Select-Object -First 10)
$events = @($rows | Sort-Object TimeCreated | Select-Object -Last 80 | ForEach-Object {
  $m = ("$($_.Message)" -replace '\s+', ' ').Trim(); if ($m.Length -gt 280) { $m = $m.Substring(0, 280) }
  @{ t=$_.TimeCreated.ToUniversalTime().ToString('o'); p=($_.ProviderName -replace '^Microsoft-Windows-', ''); id=$_.Id; m=$m } })
$crash = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\CrashControl'
@{ boot=(Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToUniversalTime().ToString('o'); now=(Get-Date).ToUniversalTime().ToString('o'); events=$events; restarts_after_stop_error=$crash.AutoReboot; minidumps=@(Get-ChildItem C:\Windows\Minidump -File).Count; memory_dump=(Test-Path C:\Windows\MEMORY.DMP) } | ConvertTo-Json -Depth 4 -Compress
'''

# Whether this start is a resume, in a second or two (FACTS takes half a minute; the resume matrix asks this twice per
# attempt): Windows' boot time, its clock, and the newest boot types it logged, newest record first.
BOOT_NOW = r'''
$ErrorActionPreference = 'SilentlyContinue'
$types = @(Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='Microsoft-Windows-Kernel-Boot'; Id=27} -MaxEvents 6 | ForEach-Object {
  $m = [regex]::Match("$($_.Message)", '0x[0-9A-Fa-f]+')
  @{ t=$_.TimeCreated.ToUniversalTime().ToString('o'); type=$m.Value.ToLower() } })
@{ boot=(Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToUniversalTime().ToString('o'); now=(Get-Date).ToUniversalTime().ToString('o'); boot_types=$types } | ConvertTo-Json -Depth 3 -Compress
'''

# Hibernation on with a full-size file, and Fast Startup on or off (0: every `shutdown /s`, and the power button too, is
# then a full shutdown). FAST_STARTUP is replaced by matrix_setup().
_MATRIX_SETUP = r'''
$power = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power'
"HiberbootEnabled before=" + (Get-ItemProperty $power).HiberbootEnabled
powercfg /h on 2>&1; "exit=$LASTEXITCODE"
powercfg /h /type full 2>&1; "exit=$LASTEXITCODE"
Set-ItemProperty $power HiberbootEnabled FAST_STARTUP
"HiberbootEnabled=" + (Get-ItemProperty $power).HiberbootEnabled
"HibernateEnabled=" + (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Power').HibernateEnabled
'''


def matrix_setup(fast_startup: bool) -> str:
    return _MATRIX_SETUP.replace("FAST_STARTUP", "1" if fast_startup else "0")


# What TUR's own agent wrote about itself (guest/agent.ps1): its starts, the serial port, why it stopped.
AGENT_LOG = r'''
(Get-Content C:\dualrun\agent.log -Tail 40 -ErrorAction SilentlyContinue) -join "`n"
if (Test-Path C:\dualrun\agent-COM2.log) { 'COM2:'; (Get-Content C:\dualrun\agent-COM2.log -Tail 20 -ErrorAction SilentlyContinue) -join "`n" }
'''

# The stop errors (bug checks) Windows logged in the last hours, from three records of its event log and nothing else: no
# dump file is opened, not even its header (it holds the same code and parameters, and no module's name).
#   bugchecks  System, WER-SystemErrorReporting 1001: the code with its parameters, and the report's identifier
#   power      System, Kernel-Power 41: BugcheckCode and its four parameters (0 after a plain power cut)
#   reports    Application, Windows Error Reporting 1001 with the event name BlueScreen: the fault bucket and P1 to P10.
#              The bucket names the module when Windows has worked one out, which may need Microsoft's server.
STOP_ERRORS = r'''
$ErrorActionPreference = 'SilentlyContinue'
$since = (Get-Date).AddHours(-4)
$cut = { param($value) $v = "$value"; if ($v.Length -gt 160) { $v.Substring(0, 160) } else { $v } }
$bugchecks = @(Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='Microsoft-Windows-WER-SystemErrorReporting'; Id=1001; StartTime=$since} -MaxEvents 30 | ForEach-Object {
  @{ t=$_.TimeCreated.ToUniversalTime().ToString('o'); bugcheck=(& $cut $_.Properties[0].Value); report=(& $cut $_.Properties[2].Value) } })
$power = @(Get-WinEvent -FilterHashtable @{LogName='System'; ProviderName='Microsoft-Windows-Kernel-Power'; Id=41; StartTime=$since} -MaxEvents 30 | ForEach-Object {
  $x = [xml]$_.ToXml(); $d = @{}
  foreach ($n in $x.Event.EventData.Data) { $d[$n.Name] = $n.'#text' }
  @{ t=$_.TimeCreated.ToUniversalTime().ToString('o'); code="$($d.BugcheckCode)"; parameters=@("$($d.BugcheckParameter1)", "$($d.BugcheckParameter2)", "$($d.BugcheckParameter3)", "$($d.BugcheckParameter4)") } })
$reports = @(Get-WinEvent -FilterHashtable @{LogName='Application'; ProviderName='Windows Error Reporting'; Id=1001; StartTime=$since} -MaxEvents 60 | Where-Object { "$($_.Properties[2].Value)" -eq 'BlueScreen' } | ForEach-Object {
  $p = $_.Properties
  @{ t=$_.TimeCreated.ToUniversalTime().ToString('o'); bucket=(& $cut $p[0].Value); signature=@(5..14 | ForEach-Object { & $cut $p[$_].Value }) } })
$crash = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\CrashControl'
@{ now=(Get-Date).ToUniversalTime().ToString('o'); restarts_after_stop_error=$crash.AutoReboot; bugchecks=$bugchecks; power=$power; reports=$reports } | ConvertTo-Json -Depth 5 -Compress
'''


def end_request(command: str) -> str:
    """A request to end the start (`shutdown /s /t 0` and the like), keeping what the command printed and
    its exit code: the first line of the answer is `exit=N`, the rest is the command's own output. Run
    48619184277 sent `shutdown /s /t 0` after a resume from hibernation, Windows never went down, and
    what the command printed was thrown away (report 5.16.1, anomaly 1)."""
    return f'{command} 2>&1 | Out-String -OutVariable said | Out-Null; "exit=$LASTEXITCODE"; "$said".Trim()'


# Locks the signed-in session (the agent runs in it: guest/agent.ps1), then says whether Windows' lock screen
# process runs (report 5.19: the power button on a guest at its lock screen, ci/experiment.py states_locked_guest).
LOCK_SCREEN = r'''
rundll32.exe user32.dll,LockWorkStation
Start-Sleep -Seconds 5
"logonui=$(@(Get-Process LogonUI -ErrorAction SilentlyContinue).Count)"
'''


def shutdown_records(since_utc: str) -> str:
    """Windows' own record of a shutdown since `since_utc` (ISO, UTC): asked when an end request has shown
    no sign of taking effect, while the agent still answers. User32 1074 (who asked), Kernel-Power 109 (the
    shutdown transition began), 42 (entering sleep), EventLog 6006 and Kernel-General 13 (going down)."""
    return rf'''
$ErrorActionPreference = 'SilentlyContinue'
$since = [DateTime]::Parse('{since_utc}').ToUniversalTime().AddSeconds(-5).ToLocalTime()
$wanted = @{{ 'User32'=@(1074); 'EventLog'=@(6006); 'Microsoft-Windows-Kernel-General'=@(13); 'Microsoft-Windows-Kernel-Power'=@(42,109) }}
$rows = @()
foreach ($p in $wanted.Keys) {{ $rows += @(Get-WinEvent -FilterHashtable @{{LogName='System'; ProviderName=$p; Id=$wanted[$p]; StartTime=$since}} -MaxEvents 10) }}
$events = @($rows | Sort-Object TimeCreated | ForEach-Object {{
  $m = ("$($_.Message)" -replace '\s+', ' ').Trim(); if ($m.Length -gt 240) {{ $m = $m.Substring(0, 240) }}
  @{{ t=$_.TimeCreated.ToUniversalTime().ToString('o'); p=($_.ProviderName -replace '^Microsoft-Windows-', ''); id=$_.Id; m=$m }} }})
$shutdown = @(Get-Process shutdown, LogonUI -ErrorAction SilentlyContinue | ForEach-Object {{ $_.ProcessName }})
@{{ now=(Get-Date).ToUniversalTime().ToString('o'); events=$events; processes=$shutdown }} | ConvertTo-Json -Depth 4 -Compress
'''


# What could make Windows restart when asked to shut down: work Windows itself has left pending for
# the next start (servicing, Windows Update, files to replace at start, Setup's own state), commands
# left to run once, and the evaluation's licence monitor. Asked before the installation's shutdown.
PENDING_RESTART = r'''
$ErrorActionPreference = 'SilentlyContinue'
$cbs = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing'
$sm = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager'
$setup = Get-ItemProperty 'HKLM:\SYSTEM\Setup'
$state = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Setup\State'
@{
  servicing_reboot_pending=(Test-Path "$cbs\RebootPending"); servicing_reboot_in_progress=(Test-Path "$cbs\RebootInProgress"); servicing_packages_pending=(Test-Path "$cbs\PackagesPending")
  windows_update_reboot_required=(Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')
  pending_file_renames=@($sm.PendingFileRenameOperations | Where-Object { $_ }).Count
  updates_exe_volatile=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Updates').UpdateExeVolatile
  setup_in_progress=$setup.SystemSetupInProgress; oobe_in_progress=$setup.OOBEInProgress; setup_type=$setup.SetupType; image_state="$($state.ImageState)"
  run_once=@((Get-Item 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce').Property)
  licence_monitor="$((Get-Service WLMS).Status)"
  fast_startup=(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power').HiberbootEnabled
} | ConvertTo-Json -Depth 3 -Compress
'''

# Windows' own disk check of C:, online, changing nothing.
DISK_CHECK = r'''
$ErrorActionPreference = 'SilentlyContinue'
$scan = "$(Repair-Volume -DriveLetter C -Scan)"
$dirty = "$(fsutil dirty query C:)"
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
$ntfs = @(Get-WinEvent -FilterHashtable @{LogName='System'; StartTime=$boot} -MaxEvents 5000 | Where-Object { $_.ProviderName -match 'Ntfs|volmgr|disk|stornvme|storahci|volsnap|Chkdsk|Wininit' -and $_.Level -le 3 } | Group-Object ProviderName, Id | ForEach-Object { @{ k=$_.Name; n=$_.Count } })
$unexpected = @(Get-WinEvent -FilterHashtable @{LogName='System'; Id=6008,41,1001; StartTime=$boot} -MaxEvents 20 | ForEach-Object { "$($_.ProviderName)/$($_.Id)" })
@{ scan=$scan; dirty=$dirty; storage_warnings=$ntfs; unexpected_shutdown_events=$unexpected } | ConvertTo-Json -Depth 4 -Compress
'''

# The full chkdsk scan (minutes). Returns its last lines.
CHKDSK = r'''
$out = (chkdsk C: /scan 2>&1 | Out-String)
$lines = $out -split "`r?`n" | Where-Object { $_.Trim() }
@{ exit=$LASTEXITCODE; tail=($lines | Select-Object -Last 14) } | ConvertTo-Json -Depth 3 -Compress
'''

# Twenty small documents with known content, and their hashes.
MAKE_DOCS = r'''
New-Item -ItemType Directory -Force C:\dualrun\docs | Out-Null
1..20 | ForEach-Object { Set-Content -Path ("C:\dualrun\docs\doc{0:D2}.txt" -f $_) -Value ("document $_ " * 200) }
'ok'
'''

DOC_HASHES = r'''
$ErrorActionPreference = 'SilentlyContinue'
$rows = @(Get-ChildItem C:\dualrun\docs -File | Sort-Object Name | ForEach-Object { @{ name=$_.Name; sha=(Get-FileHash $_.FullName -Algorithm SHA256).Hash } })
@{ count=$rows.Count; files=$rows; marker=(Test-Path C:\dualrun\marker.txt); marker_text="$(Get-Content C:\dualrun\marker.txt -ErrorAction SilentlyContinue)"; public=(Test-Path C:\Users\Public\Documents) } | ConvertTo-Json -Depth 4 -Compress
'''

# A ransomware-style change, confined to the test's own folders plus one public folder.
DESTROY = r'''
$ErrorActionPreference = 'SilentlyContinue'
Get-ChildItem C:\dualrun\docs -File | ForEach-Object {
  $bytes = New-Object byte[] 4096; (New-Object Random).NextBytes($bytes)
  [IO.File]::WriteAllBytes($_.FullName, $bytes); Rename-Item $_.FullName ($_.Name + '.locked')
}
Remove-Item C:\Users\Public\Documents -Recurse -Force
Set-Content C:\dualrun\RANSOM-NOTE.txt 'all your files'
$big = New-Object byte[] (64MB); (New-Object Random).NextBytes($big)
1..4 | ForEach-Object { [IO.File]::WriteAllBytes("C:\dualrun\junk$($_).bin", $big) }
'destroyed'
'''

# A background writer for the power-cut tests: file data and metadata, without end.
START_LOAD = r'''
$code = @'
$i = 0
$buf = New-Object byte[] (4MB); (New-Object Random).NextBytes($buf)
New-Item -ItemType Directory -Force C:\dualrun\load | Out-Null
while ($true) {
  $i++
  [IO.File]::WriteAllBytes("C:\dualrun\load\big$($i % 40).bin", $buf)
  1..50 | ForEach-Object { Set-Content "C:\dualrun\load\small-$i-$($_).txt" "x$i" }
  if ($i % 3 -eq 0) { Get-ChildItem C:\dualrun\load -Filter 'small-*' | Select-Object -First 80 | Remove-Item -Force }
  New-ItemProperty -Path 'HKCU:\Software\TurDualrun' -Name "v$($i % 20)" -Value $i -Force | Out-Null
}
'@
New-Item -Path 'HKCU:\Software\TurDualrun' -Force | Out-Null
Set-Content C:\dualrun\load.ps1 $code
Start-Process powershell.exe -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','C:\dualrun\load.ps1' -WindowStyle Hidden
'started'
'''

CLEAN_LOAD = r'''
Get-Process powershell | Where-Object { $_.Id -ne $PID -and $_.MainWindowTitle -eq '' -and $_.StartTime -gt (Get-Date).AddHours(-12) } | Out-Null
Remove-Item C:\dualrun\load -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item C:\dualrun\junk*.bin -Force -ErrorAction SilentlyContinue
"left: $(@(Get-ChildItem C:\dualrun -ErrorAction SilentlyContinue).Count)"
'''

# TUR's window helper, compiled inside Windows from this source by Windows' own compiler.
WINDOW_HELPER = r'''
if (-not ('TurWin' -as [type])) {
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Drawing; using System.Drawing.Imaging;
public static class TurWin {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] static extern IntPtr GetWindowLongPtr(IntPtr h, int i);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
  static RECT Bounds(IntPtr h) { RECT r; if (DwmGetWindowAttribute(h, 9, out r, 16) != 0) GetWindowRect(h, out r); return r; }
  public static string List() {
    var sb = new StringBuilder(); int z = 0; IntPtr fg = GetForegroundWindow();
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (!IsWindowVisible(h)) return true;
      int cloaked = 0; DwmGetWindowAttribute(h, 14, out cloaked, 4);
      RECT r = Bounds(h);
      var t = new StringBuilder(512); GetWindowText(h, t, 512);
      var c = new StringBuilder(256); GetClassName(h, c, 256);
      uint pid; GetWindowThreadProcessId(h, out pid);
      long ex = GetWindowLongPtr(h, -20).ToInt64();
      sb.Append(z++).Append('\t').Append(h.ToInt64()).Append('\t').Append(pid).Append('\t')
        .Append(r.L).Append('\t').Append(r.T).Append('\t').Append(r.R).Append('\t').Append(r.B).Append('\t')
        .Append(cloaked).Append('\t').Append(IsIconic(h) ? 1 : 0).Append('\t').Append(ex).Append('\t')
        .Append(GetWindow(h, 4).ToInt64()).Append('\t').Append(h == fg ? 1 : 0).Append('\t')
        .Append(c.ToString()).Append('\t').Append(t.ToString().Replace('\t', ' ').Replace('\n', ' ')).Append('\n');
      return true; }, IntPtr.Zero);
    return sb.ToString();
  }
  public static string Capture(long hwnd, string path) {
    IntPtr h = new IntPtr(hwnd); RECT w; GetWindowRect(h, out w);
    int width = w.R - w.L, height = w.B - w.T; if (width <= 0 || height <= 0 || width > 8000 || height > 8000) return "0\t0\t0\t0\t0\t0";
    var watch = System.Diagnostics.Stopwatch.StartNew();
    using (var bmp = new Bitmap(width, height, PixelFormat.Format32bppArgb)) {
      bool ok; using (var g = Graphics.FromImage(bmp)) { IntPtr dc = g.GetHdc(); ok = PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
      long ms = watch.ElapsedMilliseconds;
      int first = bmp.GetPixel(width / 2, height / 2).ToArgb(), differ = 0, n = 0;
      for (int y = 2; y < height; y += Math.Max(1, height / 40)) for (int x = 2; x < width; x += Math.Max(1, width / 40)) { n++; if (bmp.GetPixel(x, y).ToArgb() != first) differ++; }
      if (path != null) bmp.Save(path, ImageFormat.Png);
      return (ok ? 1 : 0) + "\t" + width + "\t" + height + "\t" + ms + "\t" + differ + "\t" + n;
    }
  }
  public static void Place(long hwnd, int x, int y, int cx, int cy) { SetWindowPos(new IntPtr(hwnd), IntPtr.Zero, x, y, cx, cy, 0x0044); }
  public static void Close(long hwnd) { PostMessage(new IntPtr(hwnd), 0x0010, IntPtr.Zero, IntPtr.Zero); }
  public static void Minimise(long hwnd) { ShowWindow(new IntPtr(hwnd), 6); }
  public static void Restore(long hwnd) { ShowWindow(new IntPtr(hwnd), 9); }
  public static void Front(long hwnd) { SetForegroundWindow(new IntPtr(hwnd)); }
}
"@
[void][TurWin]::SetProcessDPIAware()
}
'''

LIST_WINDOWS = WINDOW_HELPER + r'''
[TurWin]::List()
'''


def capture_window(hwnd: int) -> str:
    """Capture one window's own content and return 'stats<newline>base64 PNG'."""
    return WINDOW_HELPER + rf'''
$path = "C:\dualrun\capture-{hwnd}.png"
$stats = [TurWin]::Capture({hwnd}, $path)
$stats
[Convert]::ToBase64String([IO.File]::ReadAllBytes($path))
Remove-Item $path -Force
'''


def time_captures(hwnd: int, count: int = 10) -> str:
    return WINDOW_HELPER + rf'''
$ms = @(1..{count} | ForEach-Object {{ ([TurWin]::Capture({hwnd}, $null) -split "`t")[3] }})
$ms -join ','
'''
