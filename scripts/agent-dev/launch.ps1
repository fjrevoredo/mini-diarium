$ErrorActionPreference = 'Stop'
# Start-Process with a new hidden console keeps child tools out of the
# detached-process console lifecycle. Only fixed paths and a UUID are arguments.
$arguments = @('scripts/agent-dev/console.mjs', ('"' + $env:FENMARK_CLI + '"'), ('"' + $env:FENMARK_CONFIG + '"'), $env:FENMARK_ID)
$leader = Start-Process -FilePath $env:FENMARK_NODE -ArgumentList $arguments -WindowStyle Hidden -WorkingDirectory (Get-Location).Path -PassThru
$leader.Id
