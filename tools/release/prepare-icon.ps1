$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$png = Join-Path $root 'openmetalcrush-icon.png'
$ico = Join-Path $root 'openmetalcrush.ico'
if (-not (Test-Path $png)) {
    Invoke-WebRequest -UseBasicParsing -Uri 'https://raw.githubusercontent.com/juanputrerasm/OpenMTM2/main/icons/icon-256.png' -OutFile $png
}
[byte[]]$data = [IO.File]::ReadAllBytes($png)
if ($data.Length -lt 24 -or [BitConverter]::ToString($data,0,8) -ne '89-50-4E-47-0D-0A-1A-0A') { throw 'Invalid icon PNG' }
if ([BitConverter]::ToString($data,16,8) -ne '00-00-01-00-00-00-01-00') { throw 'Expected 256x256 icon PNG' }
$stream = [IO.File]::Create($ico)
$writer = New-Object IO.BinaryWriter($stream)
try {
    $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]1)
    $writer.Write([byte[]]@(0,0,0,0)); $writer.Write([uint16]1); $writer.Write([uint16]32)
    $writer.Write([uint32]$data.Length); $writer.Write([uint32]22); $writer.Write($data)
} finally { $writer.Dispose() }
