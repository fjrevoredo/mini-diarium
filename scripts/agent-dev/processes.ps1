$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$wanted = $env:FENMARK_PIDS.Split(',') -as [int[]]
$rows = foreach ($p in Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,CreationDate,ExecutablePath,CommandLine) {
    if (-not $p.CreationDate) { continue }
    [pscustomobject]@{
        pid = $p.ProcessId
        parent = $p.ParentProcessId
        born = $p.CreationDate.ToUniversalTime().ToString('o')
        exe = $p.ExecutablePath
        command = if ($wanted -contains $p.ProcessId) { $p.CommandLine }
    }
}
ConvertTo-Json -Compress -InputObject @($rows)
