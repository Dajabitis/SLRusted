# Compile only the existing library and a standalone diagnostic, outside the server.
param([Parameter(Mandatory)]$Review, [Parameter(Mandatory)]$FreshDirectory)
$ErrorActionPreference = 'Stop'
$inputPath = (Resolve-Path -LiteralPath $Review).Path
$out = (New-Item -ItemType Directory -Path $FreshDirectory).FullName
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $cargoLog = Join-Path $out 'cargo.jsonl'
    cargo build --offline --locked --jobs 2 -p sl-proto --message-format=json > $cargoLog
    if ($LASTEXITCODE) { throw 'sl-proto build failed' }
    $artifacts = Get-Content $cargoLog | ForEach-Object { $_ | ConvertFrom-Json }
    $rustArgs = @('--edition', '2024', (Join-Path $PSScriptRoot 'review_slots.rs'))
    foreach ($name in 'mirror_proto','serde_json','sl_proto') {
        $lib = @($artifacts | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq $name } |
            ForEach-Object { $_.filenames } | Where-Object { $_ -like '*.rlib' })
        if ($lib.Count -ne 1) { throw "Ambiguous $name build" }
        $rustArgs += @('--extern', "$name=$($lib[0])")
        if ($name -eq 'mirror_proto') {
            $rustArgs += @('-L', "dependency=$(Split-Path $lib[0] -Parent)")
        }
    }
    $exe = Join-Path $out 'review-slots.exe'
    rustc @rustArgs -o $exe
    if ($LASTEXITCODE) { throw 'Review compile failed' }
    & $exe $inputPath (Join-Path $out 'player-load-probe.json') | Tee-Object -FilePath (Join-Path $out 'rust-review.txt')
    if ($LASTEXITCODE) { throw 'Unexpected loader or encoder result' }
} finally { Pop-Location }
