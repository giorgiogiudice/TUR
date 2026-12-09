# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# TurWinView.ps1: the Windows view of files for TurWinCompat. Dot-sourced by
# TurWinCompat.psm1 inside try/catch, so that a mistake here leaves the
# module as it was without this file (nothing here could be run on the
# development machine; CI runs it). Functions defined here replace the
# module's earlier ones of the same name.
#
# What it does, each from Microsoft's documentation:
#
# 1. Files written in the Windows environment get Windows line ends.
#    Set-Content, Add-Content, Out-File (and with it the redirection
#    operators > and >>, which use Out-File: about_Redirection) and
#    Export-Csv end every line with [Environment]::NewLine, which is "\r\n"
#    on Windows and "\n" on Unix (System.Environment.NewLine). For a file on
#    one of the Windows environment's drive letters, or a relative path while
#    the current location is on one, these write "\r\n" as on Windows; other
#    files (Linux paths) keep Linux line ends.
#    https://learn.microsoft.com/en-us/dotnet/api/system.environment.newline
#    https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_redirection
#    https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.management/set-content
#    https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/out-file
#
# 2. PowerShell paths on a Windows drive letter use the Windows separator.
#    Get-Location, Resolve-Path, Join-Path, Split-Path and Get-ChildItem
#    -Name return C:\turfix\docs, not C:/turfix/docs (Windows path syntax:
#    https://learn.microsoft.com/en-us/dotnet/standard/io/file-path-formats).
#    Such a path was already unusable by .NET on Linux (it is not a Linux
#    path) and PowerShell's own cmdlets accept either separator, so nothing
#    that worked stops working. Provider paths (FullName, ProviderPath,
#    Convert-Path, (Get-PSDrive C).Root) stay Linux paths: they are what .NET
#    and Linux programs on TUR need.
#
# 3. File names ignore case on Windows ("Do not assume case sensitivity",
#    https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file).
#    Test-Path, Get-Item and Get-ChildItem respell a path on a Windows drive
#    letter that does not exist as typed the way it is spelled on disk, when
#    exactly one spelling matches (Wine does the same for Windows programs).
#
# 4. The default table of Get-ChildItem has Windows' columns, Mode,
#    LastWriteTime, Length, Name (TurWinCompat.format.ps1xml), with Mode as
#    the Windows environment sees a file: d (folder), l (link), a (archive:
#    Wine reports it for every file), r (read-only), h (hidden). The
#    attribute letters: Get-ChildItem's documentation ("Mode").
#    https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.management/get-childitem
#
# 5. A batch file started from PowerShell runs in cmd.exe ("When you run a
#    batch file from PowerShell, it runs in cmd.exe",
#    about_Command_Precedence / about_Run_With_PowerShell): here, in the
#    Windows environment's cmd.exe through tur-winshell --run-file, as
#    binfmt_misc does for a file with its execute bit.
#
# 6. Switch parameters given as -Switch:$false (Expand-Archive does this
#    when it calls New-Item) reach the wrapped cmdlets intact: splatting
#    $args loses the value and the cmdlet then fails with "A positional
#    parameter cannot be found that accepts argument 'False'" (run
#    48331062472, ps.expand).
#
# 7. find and hostname typed in PowerShell are Windows' commands, as on
#    Windows (find.exe, hostname.exe), through tur-winshell.
#
# 8. Select-String's matches are shown with the path relative to the
#    current folder, as on Windows (TurWinMatchInfo.format.ps1xml; the
#    examples of https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/select-string
#    show file:line:text with the file name as found from the current folder).
#
# What is deliberately NOT changed (identity, not paths): $IsWindows,
# $PSVersionTable.Platform, [Environment]::OSVersion, NewLine and
# DirectorySeparatorChar, (Get-Process).Path, [IO.Path]::GetTempPath(),
# [Environment]::GetFolderPath(), [IO.File]::Exists('C:\...'). Scripts use
# them to choose Windows-only code paths or to call .NET directly; a false
# "Windows" would send them into APIs that do not exist here.

# ---------------------------------------------------------- arguments ----

function Get-TurArgMap([string]$Command, $List) {
    # Which element of an argument list is which parameter of $Command, from
    # the cmdlet's own metadata.
    $meta = (Microsoft.PowerShell.Core\Get-Command -Name $Command -ErrorAction Stop).Parameters
    $names = @($meta.Keys)
    $named = @{}
    $free = [System.Collections.Generic.List[int]]::new()
    $colonSwitch = $false
    $i = 0
    while ($i -lt $List.Count) {
        $item = $List[$i]
        $full = $null
        $colon = $false
        if ($item -is [string] -and $item -match '^-([A-Za-z]\w*)(:?)$') {
            $given = $Matches[1]
            $colon = ($Matches[2] -eq ':')
            foreach ($n in $names) { if ($n -ieq $given) { $full = $n } }
            if (-not $full) {
                $hits = @($names | Microsoft.PowerShell.Core\Where-Object { $_ -like "$given*" })
                if ($hits.Count -eq 1) { $full = $hits[0] }
            }
            if (-not $full) {
                foreach ($p in $meta.Values) { if (@($p.Aliases) -contains $given) { $full = $p.Name } }
            }
        }
        if ($full) {
            if ($meta[$full].SwitchParameter -and -not $colon) {
                $named[$full] = $true
                $i += 1
            }
            else {
                if ($meta[$full].SwitchParameter) { $colonSwitch = $true }
                $named[$full] = $List[$i + 1]
                $i += 2
            }
            continue
        }
        $free.Add($i)
        $i += 1
    }
    [pscustomobject]@{ Named = $named; Free = $free; ColonSwitch = $colonSwitch }
}

function Get-TurBound($Map, $List, [string[]]$Positional) {
    # Every argument by name: the named ones, then the free ones in the order
    # of $Positional. $null when there are more free ones than names.
    $bound = @{}
    foreach ($k in $Map.Named.Keys) { $bound[$k] = $Map.Named[$k] }
    $queue = @($Positional | Microsoft.PowerShell.Core\Where-Object { -not $bound.ContainsKey($_) })
    if ($bound.ContainsKey('LiteralPath')) {
        $queue = @($queue | Microsoft.PowerShell.Core\Where-Object { $_ -ne 'Path' -and $_ -ne 'FilePath' })
    }
    $n = 0
    foreach ($index in $Map.Free) {
        if ($n -ge $queue.Count) { return $null }
        $bound[$queue[$n]] = $List[$index]
        $n += 1
    }
    return $bound
}

# ------------------------------------------------------- Windows view ----

function Test-TurWinLetter($Path) {
    # A path on one of the Windows environment's drive letters.
    if ($Path -is [string] -and $Path -match '^([A-Za-z]):') { return ($script:Letters -contains $Matches[1]) }
    return $false
}

function Test-TurHereOnLetter {
    $here = Microsoft.PowerShell.Management\Get-Location
    return ($null -ne $here.Drive -and $here.Provider.Name -eq 'FileSystem' -and $script:Letters -contains $here.Drive.Name)
}

function Test-TurWinFile($Path) {
    # A file of the Windows environment: on one of its drive letters, or
    # relative while the current location is on one.
    $Path = @($Path)[0]
    if ($Path -isnot [string] -or -not $Path) { return $false }
    if ($Path -match '^[A-Za-z]:') { return (Test-TurWinLetter $Path) }
    if ($Path -match '^(/|~|\\\\|[A-Za-z][\w.]*::|[A-Za-z]{2,}:)') { return $false }
    return (Test-TurHereOnLetter)
}

function ConvertTo-TurWinPathInfo($Item) {
    try {
        if ($Item -is [System.Management.Automation.PathInfo] -and $Item.Provider.Name -eq 'FileSystem' -and
            (Test-TurWinLetter $Item.Path)) {
            $win = $Item.Path.Replace('/', '\')
            if ($win -match '^[A-Za-z]:$') { $win += '\' }
            # A copy with the same properties and type name (so it is shown
            # as a PathInfo), the path in Windows notation; the provider
            # path stays the Linux one.
            $view = [pscustomobject]@{ Drive = $Item.Drive; Provider = $Item.Provider; ProviderPath = $Item.ProviderPath; Path = $win }
            $view.PSObject.TypeNames.Insert(0, 'System.Management.Automation.PathInfo')
            try {
                $view | Microsoft.PowerShell.Utility\Add-Member -MemberType ScriptMethod -Name ToString -Value { $this.Path } -Force -ErrorAction Stop
            }
            catch { }
            return $view
        }
    }
    catch { }
    return $Item
}

function ConvertTo-TurWinName {
    # In a pipeline: strings with the Windows separator when $Enabled.
    param([bool]$Enabled)
    process { if ($Enabled -and $_ -is [string]) { $_.Replace('/', '\') } else { $_ } }
}

function Resolve-TurCase($Path) {
    # A path on a Windows drive letter that does not exist as typed, spelled
    # the way the folders on disk are, when exactly one spelling matches.
    if ($Path -isnot [string] -or $Path -match '[*?\[]' -or -not (Test-TurWinLetter $Path)) { return $Path }
    try {
        if (Microsoft.PowerShell.Management\Test-Path -LiteralPath $Path) { return $Path }
        $letter = $Path.Substring(0, 1).ToUpper()
        $here = (Microsoft.PowerShell.Management\Get-PSDrive -Name $letter -ErrorAction Stop).Root
        $spelled = @()
        foreach ($part in @($Path.Substring(2) -split '[\\/]+' | Microsoft.PowerShell.Core\Where-Object { $_ })) {
            if ($part -eq '.' -or $part -eq '..') { return $Path }
            $exact = [System.IO.Path]::Combine($here, $part)
            if ([System.IO.Directory]::Exists($exact) -or [System.IO.File]::Exists($exact)) {
                $here = $exact
                $spelled += $part
                continue
            }
            if (-not [System.IO.Directory]::Exists($here)) { return $Path }
            $hits = @([System.IO.Directory]::GetFileSystemEntries($here) |
                Microsoft.PowerShell.Core\Where-Object { [System.IO.Path]::GetFileName($_) -ieq $part })
            if ($hits.Count -ne 1) { return $Path }
            $here = $hits[0]
            $spelled += [System.IO.Path]::GetFileName($hits[0])
        }
        return "${letter}:\" + ($spelled -join '\')
    }
    catch { return $Path }
}

function Get-TurItemPlan([string]$Command, $List) {
    # For an item cmdlet: the parsed arguments, where the path is, its
    # respelling, and whether it is seen through a Windows drive letter.
    try {
        $map = Get-TurArgMap $Command $List
        $at = -1
        $path = $null
        if ($map.Named.ContainsKey('LiteralPath')) { $path = $map.Named['LiteralPath'] }
        elseif ($map.Named.ContainsKey('Path')) { $path = $map.Named['Path'] }
        elseif ($map.Free.Count -gt 0) { $at = $map.Free[0]; $path = $List[$at] }
        if ($at -lt 0 -and $null -ne $path) {
            for ($i = 0; $i -lt $List.Count - 1; $i++) {
                if ($List[$i] -is [string] -and $List[$i] -match '^-(LiteralPath|Path|PSPath|LP)(:?)$' -and
                    [object]::ReferenceEquals($List[$i + 1], $path)) { $at = $i + 1 }
            }
        }
        $fixed = if ($path -is [string]) { Resolve-TurCase $path } else { $path }
        if ($map.Named.ContainsKey('LiteralPath')) { $map.Named['LiteralPath'] = $fixed }
        elseif ($map.Named.ContainsKey('Path')) { $map.Named['Path'] = $fixed }
        $view = if ($null -eq $path) { Test-TurHereOnLetter } else { Test-TurWinFile $fixed }
        return [pscustomobject]@{ Map = $map; At = $at; Fixed = $fixed; WinView = $view }
    }
    catch { return $null }
}

# -------------------------------------------------- the item cmdlets ----

function Get-Item {
    if ($null -ne (Find-TurRegArg $args)) { return (Invoke-TurRegistry 'Get-Item' $args) }
    $plan = Get-TurItemPlan 'Microsoft.PowerShell.Management\Get-Item' $args
    if ($plan -and $plan.At -ge 0) { $args[$plan.At] = $plan.Fixed }
    if ($plan -and $plan.Map.ColonSwitch) {
        $bound = Get-TurBound $plan.Map $args @('Path')
        if ($bound) {
            if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Get-Item @bound } else { Microsoft.PowerShell.Management\Get-Item @bound }
            return
        }
    }
    if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Get-Item @args }
    else { Microsoft.PowerShell.Management\Get-Item @args }
}

function Get-ChildItem {
    if ($null -ne (Find-TurRegArg $args)) { return (Invoke-TurRegistry 'Get-ChildItem' $args) }
    $plan = Get-TurItemPlan 'Microsoft.PowerShell.Management\Get-ChildItem' $args
    if ($plan -and $plan.At -ge 0) { $args[$plan.At] = $plan.Fixed }
    $names = [bool]($plan -and $plan.WinView -and $plan.Map.Named.ContainsKey('Name') -and $plan.Map.Named['Name'] -eq $true)
    if ($plan -and $plan.Map.ColonSwitch) {
        $bound = Get-TurBound $plan.Map $args @('Path', 'Filter')
        if ($bound) {
            if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Get-ChildItem @bound | ConvertTo-TurWinName $names }
            else { Microsoft.PowerShell.Management\Get-ChildItem @bound | ConvertTo-TurWinName $names }
            return
        }
    }
    if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Get-ChildItem @args | ConvertTo-TurWinName $names }
    else { Microsoft.PowerShell.Management\Get-ChildItem @args | ConvertTo-TurWinName $names }
}

function Test-Path {
    if ($null -ne (Find-TurRegArg $args)) { return (Invoke-TurRegistry 'Test-Path' $args) }
    $plan = Get-TurItemPlan 'Microsoft.PowerShell.Management\Test-Path' $args
    if ($plan -and $plan.At -ge 0) { $args[$plan.At] = $plan.Fixed }
    if ($plan -and $plan.Map.ColonSwitch) {
        $bound = Get-TurBound $plan.Map $args @('Path')
        if ($bound) {
            if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Test-Path @bound } else { Microsoft.PowerShell.Management\Test-Path @bound }
            return
        }
    }
    if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Test-Path @args }
    else { Microsoft.PowerShell.Management\Test-Path @args }
}

function New-Item {
    if ($null -ne (Find-TurRegArg $args)) { return (Invoke-TurRegistry 'New-Item' $args) }
    $map = $null
    try { $map = Get-TurArgMap 'Microsoft.PowerShell.Management\New-Item' $args } catch { $map = $null }
    if ($map -and $map.ColonSwitch) {
        $bound = Get-TurBound $map $args @('Path')
        if ($bound) {
            if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\New-Item @bound } else { Microsoft.PowerShell.Management\New-Item @bound }
            return
        }
    }
    if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\New-Item @args }
    else { Microsoft.PowerShell.Management\New-Item @args }
}

function Remove-Item {
    if ($null -ne (Find-TurRegArg $args)) { return (Invoke-TurRegistry 'Remove-Item' $args) }
    $why = Test-TurLeavesEnvironment $args
    if ($why) {
        Write-TurNote 'refused' $why
        Microsoft.PowerShell.Utility\Write-Error -Message "Remove-Item: refused by TUR. $why" -Category PermissionDenied
        return
    }
    $map = $null
    try { $map = Get-TurArgMap 'Microsoft.PowerShell.Management\Remove-Item' $args } catch { $map = $null }
    if ($map -and $map.ColonSwitch) {
        $bound = Get-TurBound $map $args @('Path')
        if ($bound) {
            if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Remove-Item @bound } else { Microsoft.PowerShell.Management\Remove-Item @bound }
            return
        }
    }
    if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Remove-Item @args }
    else { Microsoft.PowerShell.Management\Remove-Item @args }
}

# ------------------------------------------------------------ paths ----

function Get-Location {
    foreach ($item in @(Microsoft.PowerShell.Management\Get-Location @args)) { ConvertTo-TurWinPathInfo $item }
}

function Resolve-Path {
    $relative = $false
    try { $relative = (Get-TurArgMap 'Microsoft.PowerShell.Management\Resolve-Path' $args).Named.ContainsKey('Relative') } catch { }
    $result = if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Resolve-Path @args }
    else { Microsoft.PowerShell.Management\Resolve-Path @args }
    $here = $false
    if ($relative) { try { $here = Test-TurHereOnLetter } catch { } }
    foreach ($item in @($result)) {
        if ($item -is [string]) { if ($here) { $item.Replace('/', '\') } else { $item } }
        else { ConvertTo-TurWinPathInfo $item }
    }
}

function Get-TurPathView([string]$Command, $List, [string[]]$Positional) {
    # Whether the first path given to Join-Path or Split-Path is seen
    # through a Windows drive letter.
    try {
        $map = Get-TurArgMap $Command $List
        $bound = Get-TurBound $map $List $Positional
        if (-not $bound) { return $false }
        $first = if ($bound.ContainsKey('LiteralPath')) { $bound['LiteralPath'] } else { $bound['Path'] }
        return [bool](Test-TurWinFile $first)
    }
    catch { return $false }
}

function Join-Path {
    $view = Get-TurPathView 'Microsoft.PowerShell.Management\Join-Path' $args @('Path', 'ChildPath')
    if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Join-Path @args | ConvertTo-TurWinName $view }
    else { Microsoft.PowerShell.Management\Join-Path @args | ConvertTo-TurWinName $view }
}

function Split-Path {
    $view = Get-TurPathView 'Microsoft.PowerShell.Management\Split-Path' $args @('Path')
    if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Split-Path @args | ConvertTo-TurWinName $view }
    else { Microsoft.PowerShell.Management\Split-Path @args | ConvertTo-TurWinName $view }
}

# ------------------------------------------------- writing text files ----

function Join-TurLines($Lines) {
    # Each line followed by Windows' line end.
    $text = [System.Text.StringBuilder]::new()
    foreach ($line in @($Lines)) { $null = $text.Append([string]$line).Append("`r`n") }
    $text.ToString()
}

function Get-TurTextPlan([string]$Command, $List, [string[]]$Positional, [string]$PathName, [string[]]$Unchanged) {
    # The arguments of a text-writing cmdlet by name, or $null when it is to
    # run unchanged: not a file of the Windows environment, or an option
    # that already decides the line ends (-NoNewline, -AsByteStream, ...).
    try {
        $map = Get-TurArgMap $Command $List
        foreach ($name in $Unchanged) { if ($map.Named.ContainsKey($name)) { return $null } }
        $bound = Get-TurBound $map $List $Positional
        if (-not $bound) { return $null }
        $target = if ($bound.ContainsKey('LiteralPath')) { $bound['LiteralPath'] } else { $bound[$PathName] }
        if (@($target).Count -ne 1 -or -not (Test-TurWinFile $target)) { return $null }
        return $bound
    }
    catch { return $null }
}

function Set-Content {
    $bound = Get-TurTextPlan 'Microsoft.PowerShell.Management\Set-Content' $args @('Path', 'Value') 'Path' @('NoNewline', 'AsByteStream', 'Stream', 'WhatIf', 'Confirm')
    if (-not $bound) {
        if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Set-Content @args }
        else { Microsoft.PowerShell.Management\Set-Content @args }
        return
    }
    $values = if ($bound.ContainsKey('Value')) { @($bound['Value']) } elseif ($MyInvocation.ExpectingInput) { @($input) } else { @() }
    $bound.Remove('Value')
    Microsoft.PowerShell.Management\Set-Content @bound -Value (Join-TurLines $values) -NoNewline
}

function Add-Content {
    $bound = Get-TurTextPlan 'Microsoft.PowerShell.Management\Add-Content' $args @('Path', 'Value') 'Path' @('NoNewline', 'AsByteStream', 'Stream', 'WhatIf', 'Confirm')
    if (-not $bound) {
        if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Management\Add-Content @args }
        else { Microsoft.PowerShell.Management\Add-Content @args }
        return
    }
    $values = if ($bound.ContainsKey('Value')) { @($bound['Value']) } elseif ($MyInvocation.ExpectingInput) { @($input) } else { @() }
    $bound.Remove('Value')
    Microsoft.PowerShell.Management\Add-Content @bound -Value (Join-TurLines $values) -NoNewline
}

function Out-File {
    $bound = Get-TurTextPlan 'Microsoft.PowerShell.Utility\Out-File' $args @('FilePath', 'Encoding') 'FilePath' @('NoNewline', 'WhatIf', 'Confirm')
    if (-not $bound) {
        if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Utility\Out-File @args }
        else { Microsoft.PowerShell.Utility\Out-File @args }
        return
    }
    $objects = if ($bound.ContainsKey('InputObject')) { @($bound['InputObject']) } elseif ($MyInvocation.ExpectingInput) { @($input) } else { @() }
    $bound.Remove('InputObject')
    $width = @{}
    if ($bound.ContainsKey('Width')) { $width['Width'] = $bound['Width'] }
    $lines = if ($objects.Count) { @($objects | Microsoft.PowerShell.Utility\Out-String -Stream @width) } else { @() }
    Microsoft.PowerShell.Utility\Out-File @bound -InputObject (Join-TurLines $lines) -NoNewline
}

function Export-Csv {
    $bound = Get-TurTextPlan 'Microsoft.PowerShell.Utility\Export-Csv' $args @('Path', 'Delimiter') 'Path' @('Append', 'NoClobber', 'WhatIf', 'Confirm')
    if (-not $bound) {
        if ($MyInvocation.ExpectingInput) { $input | Microsoft.PowerShell.Utility\Export-Csv @args }
        else { Microsoft.PowerShell.Utility\Export-Csv @args }
        return
    }
    $objects = if ($bound.ContainsKey('InputObject')) { @($bound['InputObject']) } elseif ($MyInvocation.ExpectingInput) { @($input) } else { @() }
    $csv = @{}
    foreach ($name in 'Delimiter', 'UseCulture', 'IncludeTypeInformation', 'NoTypeInformation', 'QuoteFields', 'UseQuotes', 'NoHeader') {
        if ($bound.ContainsKey($name)) { $csv[$name] = $bound[$name] }
    }
    $write = @{}
    foreach ($name in 'Path', 'LiteralPath', 'Encoding', 'Force') {
        if ($bound.ContainsKey($name)) { $write[$name] = $bound[$name] }
    }
    $lines = if ($objects.Count) { @($objects | Microsoft.PowerShell.Utility\ConvertTo-Csv @csv) } else { @() }
    Microsoft.PowerShell.Management\Set-Content @write -Value (Join-TurLines $lines) -NoNewline
}

# ------------------------------------------- batch files, find, hostname ----

function Initialize-TurWinView {
    $winshell = $script:Winshell
    if ($winshell) {
        foreach ($tool in 'find', 'hostname') {
            $body = "if (`$MyInvocation.ExpectingInput) { `$input | & 'python3' '$winshell' --argv $tool @args } " +
            "else { & 'python3' '$winshell' --argv $tool @args }"
            $block = [scriptblock]::Create($body)
            Microsoft.PowerShell.Management\Set-Item -Path "function:global:$tool" -Value $block
            Microsoft.PowerShell.Management\Set-Item -Path "function:global:$tool.exe" -Value $block
        }
        # Replaces any earlier PreCommandLookupAction of the session (a
        # prototype limit: a product would chain them).
        $ExecutionContext.InvokeCommand.PreCommandLookupAction = {
            param([string]$Name, $Lookup)
            try {
                if ($Name -notmatch '[\\/]' -or $Name -notmatch '(?i)\.(bat|cmd)$') { return }
                $found = Microsoft.PowerShell.Management\Resolve-Path -LiteralPath $Name -ErrorAction Ignore
                if (-not $found -or $found.Provider.Name -ne 'FileSystem') { return }
                $file = $found.ProviderPath
                $Lookup.CommandScriptBlock = { & 'python3' $winshell --run-file $file @args }.GetNewClosure()
                $Lookup.StopSearch = $true
            }
            catch { }
        }.GetNewClosure()
    }
    # Each view file on its own: one that fails to load leaves the others.
    $failed = @()
    foreach ($name in 'TurWinCompat.format.ps1xml', 'TurWinMatchInfo.format.ps1xml') {
        $format = Microsoft.PowerShell.Management\Join-Path $PSScriptRoot $name
        try {
            if (Microsoft.PowerShell.Management\Test-Path -LiteralPath $format) {
                Microsoft.PowerShell.Utility\Update-FormatData -PrependPath $format -ErrorAction Stop
            }
        }
        catch { $failed += "${name}: $($_.Exception.Message)" }
    }
    if ($failed) { Write-TurNote 'note' ("TurWinCompat: views not loaded: " + ($failed -join '; ')) }
}

function Get-TurWinMode($Item) {
    # Mode as the Windows environment sees the item (see 4. above).
    try {
        $attrs = $Item.Attributes
        $link = [bool]($attrs -band [System.IO.FileAttributes]::ReparsePoint) -or [bool]$Item.LinkType
        $dir = $Item -is [System.IO.DirectoryInfo]
        $first = if ($link) { 'l' } elseif ($dir) { 'd' } else { '-' }
        $archive = if (-not $dir) { 'a' } else { '-' }
        $readOnly = if (-not $dir -and ($attrs -band [System.IO.FileAttributes]::ReadOnly)) { 'r' } else { '-' }
        $hidden = if ($Item.Name.StartsWith('.') -or ($attrs -band [System.IO.FileAttributes]::Hidden)) { 'h' } else { '-' }
        return "$first$archive$readOnly$hidden-"
    }
    catch { return '-----' }
}

function ConvertTo-TurWinParent($Item) {
    # The folder of an item in Windows notation, for the table's heading.
    try {
        $parent = "$($Item.PSParentPath)" -replace '^.*?::', ''
        $best = $null
        foreach ($letter in $script:Letters) {
            $root = (Microsoft.PowerShell.Management\Get-PSDrive -Name $letter -ErrorAction Stop).Root.TrimEnd('/')
            if ($parent -eq $root -or $parent.StartsWith("$root/")) {
                if (-not $best -or $root.Length -gt $best[1].Length) { $best = @($letter, $root) }
            }
        }
        if (-not $best) { return $parent }
        $rest = $parent.Substring($best[1].Length).Replace('/', '\')
        if (-not $rest) { $rest = '\' }
        return "$($best[0]):$rest"
    }
    catch { return "$($Item.PSParentPath)" }
}
