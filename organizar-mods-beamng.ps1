#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$ModsPath,
    [string]$DisabledPath,
    [switch]$Gui,
    [switch]$WhatIf
)

$ErrorActionPreference = 'Stop'
try {
    Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction Stop
} catch {
    Write-Warning "Nao foi possivel carregar o suporte ZIP do Windows PowerShell: $($_.Exception.Message)"
    return
}

if ($Gui) {
    if ([System.Threading.Thread]::CurrentThread.ApartmentState -ne [System.Threading.ApartmentState]::STA) {
        Write-Warning 'A interface grafica precisa de uma sessao STA. Inicie o Windows PowerShell com -STA.'
        return
    }
    try {
        Add-Type -AssemblyName System.Windows.Forms -ErrorAction Stop
        Add-Type -AssemblyName System.Drawing -ErrorAction Stop
    } catch {
        Write-Warning "Nao foi possivel iniciar a interface grafica: $($_.Exception.Message)"
        return
    }
}

$categories = @(
    'Veiculos completos',
    'Configs e carrocerias',
    'Pecas e upgrades',
    'Mapas',
    'Graficos',
    'Sons',
    'UI-HUD',
    'Mecanica-gameplay',
    'Outros'
)

$legacyFolders = @(
    'Carros',
    'Carros extras',
    'Pecas de carros',
    'Pecas extras',
    'Mods de graficos',
    'UI'
)

$managedFolders = @($categories + $legacyFolders | Sort-Object -Unique)

function Get-ModsCandidates {
    if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        return @()
    }

    $beamNgRoot = Join-Path $env:LOCALAPPDATA 'BeamNG.drive'
    if (-not (Test-Path -LiteralPath $beamNgRoot -PathType Container)) {
        return @()
    }

    $candidates = New-Object 'System.Collections.Generic.List[string]'
    $rootMods = Join-Path $beamNgRoot 'mods'
    if (Test-Path -LiteralPath $rootMods -PathType Container) {
        $candidates.Add((Get-Item -LiteralPath $rootMods -ErrorAction Stop).FullName)
    }

    foreach ($userFolder in Get-ChildItem -LiteralPath $beamNgRoot -Directory -ErrorAction SilentlyContinue) {
        $candidate = Join-Path $userFolder.FullName 'mods'
        if (Test-Path -LiteralPath $candidate -PathType Container) {
            $candidates.Add((Get-Item -LiteralPath $candidate -ErrorAction Stop).FullName)
        }
    }

    @($candidates.ToArray() | Sort-Object -Unique)
}

function Resolve-ModsDirectory {
    param([string]$RequestedPath)

    if (-not [string]::IsNullOrWhiteSpace($RequestedPath)) {
        if (Test-Path -LiteralPath $RequestedPath -PathType Container) {
            return (Get-Item -LiteralPath $RequestedPath -ErrorAction Stop).FullName
        }

        Write-Warning "A pasta informada nao existe ou nao esta acessivel: $RequestedPath"
        return $null
    }

    $candidates = @(Get-ModsCandidates)
    if ($candidates.Count -eq 1) {
        return $candidates[0]
    }
    if ($candidates.Count -gt 1) {
        Write-Host 'Encontrei varias pastas mods. Escolha uma:'
        for ($index = 0; $index -lt $candidates.Count; $index++) {
            Write-Host ('[{0}] {1}' -f ($index + 1), $candidates[$index])
        }

        while ($true) {
            $choice = Read-Host 'Numero da pasta ou C para informar outro caminho'
            $candidateIndex = 0
            if ($choice -match '^\d+$' -and
                [int]::TryParse($choice, [ref]$candidateIndex) -and
                $candidateIndex -ge 1 -and
                $candidateIndex -le $candidates.Count) {
                return $candidates[$candidateIndex - 1]
            }
            if ($choice -match '^[cC]$') {
                break
            }
            Write-Warning 'Escolha invalida.'
        }
    } else {
        Write-Host 'Nao encontrei automaticamente uma pasta mods.'
    }

    while ($true) {
        $enteredPath = Read-Host 'Informe o caminho da pasta mods ou pressione Enter para sair'
        if ([string]::IsNullOrWhiteSpace($enteredPath)) {
            return $null
        }
        if (Test-Path -LiteralPath $enteredPath -PathType Container) {
            return (Get-Item -LiteralPath $enteredPath -ErrorAction Stop).FullName
        }
        Write-Warning "Pasta inexistente ou inacessivel: $enteredPath"
    }
}

function Resolve-DisabledDirectory {
    param(
        [Parameter(Mandatory)][string]$ActiveDirectory,
        [string]$RequestedPath
    )

    if ([string]::IsNullOrWhiteSpace($RequestedPath)) {
        $parent = Split-Path -Parent $ActiveDirectory
        $RequestedPath = Join-Path $parent 'mods-desativados'
    }

    $activeFullPath = [System.IO.Path]::GetFullPath($ActiveDirectory).TrimEnd('\') + '\'
    $disabledFullPath = [System.IO.Path]::GetFullPath($RequestedPath)
    $disabledPathWithSeparator = $disabledFullPath.TrimEnd('\') + '\'
    if ([string]::Equals(
            $activeFullPath.TrimEnd('\'),
            $disabledFullPath.TrimEnd('\'),
            [System.StringComparison]::OrdinalIgnoreCase
        ) -or $disabledPathWithSeparator.StartsWith($activeFullPath, [System.StringComparison]::OrdinalIgnoreCase)) {
        Write-Warning 'A pasta de mods desativados deve ficar fora da pasta ativa e de suas subpastas.'
        return $null
    }
    if (Test-Path -LiteralPath $disabledFullPath -PathType Leaf) {
        Write-Warning "O caminho de desativados aponta para um arquivo: $disabledFullPath"
        return $null
    }

    $disabledFullPath
}

function Read-ModArchive {
    param([Parameter(Mandatory)][string]$Path)

    $entryPaths = New-Object 'System.Collections.Generic.List[string]'
    $metadataFields = @{
        title         = New-Object 'System.Collections.Generic.List[string]'
        tag_line      = New-Object 'System.Collections.Generic.List[string]'
        message       = New-Object 'System.Collections.Generic.List[string]'
        category_title = New-Object 'System.Collections.Generic.List[string]'
    }
    $archive = $null

    try {
        $archive = [System.IO.Compression.ZipFile]::OpenRead($Path)
    } catch {
        Write-Warning "Nao foi possivel ler o ZIP '$Path': $($_.Exception.Message). O arquivo sera ignorado."
        return [pscustomobject]@{
            EntryPaths   = @()
            Metadata     = $metadataFields
            IsReadable   = $false
            IsRecognized = $false
        }
    }

    try {
        foreach ($entry in $archive.Entries) {
            if (-not [string]::IsNullOrWhiteSpace($entry.FullName)) {
                $entryPaths.Add($entry.FullName.Replace('\', '/'))
            }
        }

        $infoEntries = @(
            $archive.Entries |
                Where-Object { $_.FullName -match '(^|/)mod_info/[^/]+/info\.json$' } |
                Select-Object -First 5
        )

        foreach ($entry in $infoEntries) {
            if ($entry.Length -gt 1048576) {
                Write-Warning "Metadado grande demais para leitura, ignorado: $($entry.FullName) em '$Path'."
                continue
            }

            $reader = $null
            try {
                $reader = [System.IO.StreamReader]::new($entry.Open())
                $jsonText = $reader.ReadToEnd()
            } catch {
                Write-Warning "Falha ao ler '$($entry.FullName)' em '$Path': $($_.Exception.Message)"
                continue
            } finally {
                if ($null -ne $reader) {
                    $reader.Dispose()
                }
            }

            if ([string]::IsNullOrWhiteSpace($jsonText)) {
                continue
            }

            try {
                $metadata = ConvertFrom-Json -InputObject $jsonText -ErrorAction Stop
            } catch {
                Write-Warning "JSON invalido em '$($entry.FullName)' dentro de '$Path': $($_.Exception.Message)"
                continue
            }

            foreach ($field in @('title', 'tag_line', 'message', 'category_title')) {
                $property = $metadata.PSObject.Properties[$field]
                if ($null -ne $property -and $property.Value -is [string] -and
                    -not [string]::IsNullOrWhiteSpace($property.Value)) {
                    $metadataFields[$field].Add($property.Value)
                }
            }
        }
    } finally {
        $archive.Dispose()
    }

    $paths = @($entryPaths.ToArray() | ForEach-Object { $_.ToLowerInvariant() })
    $hasModInfo = @($paths | Where-Object { $_ -match '^mod_info/[^/]+/info\.json$' }).Count -gt 0
    $hasBeamNgContent = @(
        $paths | Where-Object { $_ -match '^(vehicles|levels|ui|art|lua|gameplay|settings)/' }
    ).Count -gt 0

    [pscustomobject]@{
        EntryPaths = @($entryPaths.ToArray())
        Metadata   = $metadataFields
        IsReadable = $true
        IsRecognized = ($hasModInfo -or $hasBeamNgContent)
    }
}

function Get-ModClassification {
    param(
        [Parameter(Mandatory)][string]$BaseName,
        [Parameter(Mandatory)][AllowEmptyCollection()][string[]]$EntryPaths,
        [Parameter(Mandatory)][hashtable]$Metadata
    )

    $filenameText = [regex]::Replace($BaseName, '([a-z0-9])([A-Z])', '$1 $2')
    $filenameText = [regex]::Replace($filenameText, '[_\-.]+', ' ')
    $titleText = $Metadata.title -join ' '
    $tagText = $Metadata.tag_line -join ' '
    $messageText = $Metadata.message -join ' '
    $categoryText = $Metadata.category_title -join ' '
    $shortText = "$filenameText $titleText $tagText"
    $allText = "$shortText $messageText $categoryText"
    $paths = @($EntryPaths | ForEach-Object { $_.ToLowerInvariant() })
    $vehiclePaths = @($paths | Where-Object { $_ -match '^vehicles/[^/]+/' })
    $vehicleFolders = @(
        $vehiclePaths |
            ForEach-Object { ($_ -split '/')[1] } |
            Sort-Object -Unique
    )

    $hasUiFiles = @($paths | Where-Object { $_ -match '^(ui/|lua/ge/extensions/ui/)' }).Count -gt 0
    $hasLevelFiles = @($paths | Where-Object { $_ -match '^levels/' }).Count -gt 0
    $hasMissionFiles = @($paths | Where-Object { $_ -match '^gameplay/missions/' }).Count -gt 0
    $hasMechanicsCode = @(
        $paths | Where-Object { $_ -match '^lua/vehicle/(powertrain|extensions)/' }
    ).Count -gt 0
    $hasGraphicsFiles = @(
        $paths | Where-Object { $_ -match '(^|/)(postfx|shaders|reshade)/' }
    ).Count -gt 0
    $hasSoundFiles = @(
        $paths | Where-Object { $_ -match '(^|/)art/sound/' -or $_ -match '\.(wav|ogg|mp3|flac)$' }
    ).Count -gt 0
    $hasVehicleFiles = @($paths | Where-Object { $_ -match '^vehicles/' }).Count -gt 0
    $hasConfigFiles = @($paths | Where-Object { $_ -match '\.pc$' }).Count -gt 0

    $shortLower = $shortText.ToLowerInvariant()
    $allLower = $allText.ToLowerInvariant()
    $uiPattern = '\b(ui|hud|dashboard|gauges?|mfd|user interface|instrument cluster|cheat menu|music player|vehicle customization)\b'
    $mapPattern = '\b(maps?|mapas?|tracks?|circuits?|speedway|raceway|rallycross|terrain|complex|motorsports)\b'
    $graphicsPattern = '\b(graphics?|visuals?|reshade|shaders?|post[\s-]?fx|pp filter|skybox|weather|volumetric smoke|lighting)\b'
    $mechanicsPattern = '\b(gameplay|physics|damage|punctures?|diesel runaway|tire system|tyre system|powertrain builder|engine building|vehicle systems simulation|slot generator|tow jobs|tie down|missions?|mission pack|load weight|global values tuning|engine breaker|engine impact fire|indestructible engines|overhaul)\b'
    $partsPattern = '\b(parts?|components?|engines?|powertrains?|turbos?|tires?|tyres?|wheels?|suspensions?|brakes?|bumpers?|hoods?|carbon fiber|body kits?|interiors?|exhausts?|swaps?|tuning|upgrades?|performance|customization parts|headlights?)\b'
    $soundPackPattern = '\b(sound pack|audio pack|sound mod|audio mod|improved sounds?)\b'
    $soundPattern = '\b(sounds?|audio|sound effects?)\b'
    $configPattern = '\b(configs?|configurations?|variants?|body styles?|body variants?|expansion pack|add[\s-]?on|addons?|skins?|liveries|collection)\b'
    $newVehiclePattern = '\b(new vehicle|new car|complete vehicle|standalone vehicle|adds? (a )?(new )?(car|vehicle|truck)|vehicle mod|car mod)\b'

    if ($hasUiFiles -or $shortLower -match $uiPattern) {
        return [pscustomobject]@{ Category = 'UI-HUD'; Evidence = 'Caminhos ou metadados indicam interface, painel ou HUD.' }
    }
    if ($hasLevelFiles -or ($shortLower -match $mapPattern -and -not $hasMissionFiles -and -not $hasVehicleFiles)) {
        return [pscustomobject]@{ Category = 'Mapas'; Evidence = 'Encontrados arquivos de nivel ou termos de mapa/pista.' }
    }
    if ($hasMissionFiles -or $allLower -match $mechanicsPattern -or
        ($hasMechanicsCode -and $allLower -match '\b(engine|tire|tyre|vehicle|powertrain|slot)\b')) {
        return [pscustomobject]@{ Category = 'Mecanica-gameplay'; Evidence = 'Encontrados scripts, missoes ou termos de mecanica/gameplay.' }
    }
    if ($hasGraphicsFiles -or $shortLower -match $graphicsPattern) {
        return [pscustomobject]@{ Category = 'Graficos'; Evidence = 'Encontrados caminhos ou metadados de efeitos graficos.' }
    }
    if ($allLower -match $soundPackPattern) {
        return [pscustomobject]@{ Category = 'Sons'; Evidence = 'Metadados identificam um pacote de som.' }
    }
    if ($hasVehicleFiles -and $hasConfigFiles) {
        return [pscustomobject]@{ Category = 'Configs e carrocerias'; Evidence = 'Encontrados arquivos .pc de configuracao de veiculo.' }
    }
    if (-not $hasVehicleFiles -and ($hasSoundFiles -or $shortLower -match $soundPattern)) {
        return [pscustomobject]@{ Category = 'Sons'; Evidence = 'Encontrados arquivos ou metadados de audio.' }
    }
    if ($allLower -match $partsPattern -and ($hasVehicleFiles -or $allLower -match '\b(parts?|components?|engines?|powertrain|turbo|tires?|tyres?|wheels?)\b')) {
        return [pscustomobject]@{ Category = 'Pecas e upgrades'; Evidence = 'Metadados ou arquivos indicam pecas, motores ou upgrades.' }
    }
    if ($hasVehicleFiles) {
        if ($allLower -match $configPattern -or $hasConfigFiles) {
            return [pscustomobject]@{ Category = 'Configs e carrocerias'; Evidence = 'Arquivos de veiculo acompanhados de configuracoes ou variantes.' }
        }

        $normalizedName = [regex]::Replace($BaseName.ToLowerInvariant(), '[^a-z0-9]', '')
        $normalizedTitle = [regex]::Replace($titleText.ToLowerInvariant(), '[^a-z0-9]', '')
        $matchingFolder = $vehicleFolders |
            Where-Object {
                $folderName = [regex]::Replace($_, '[^a-z0-9]', '')
                $folderName.Length -ge 4 -and (
                    ($normalizedName.Length -ge 4 -and (
                        $normalizedName.Contains($folderName) -or
                        $folderName.Contains($normalizedName)
                    )) -or
                    ($normalizedTitle.Length -ge 4 -and (
                        $normalizedTitle.Contains($folderName) -or
                        $folderName.Contains($normalizedTitle)
                    ))
                )
            } |
            Select-Object -First 1

        if ($allLower -match $newVehiclePattern -or $null -ne $matchingFolder) {
            return [pscustomobject]@{ Category = 'Veiculos completos'; Evidence = 'Arquivos de veiculo correspondem ao nome ou a descricao do ZIP.' }
        }

        return [pscustomobject]@{ Category = 'Outros'; Evidence = 'Ha arquivos de veiculo, mas nao da para distinguir um veiculo completo de um complemento.' }
    }

    [pscustomobject]@{ Category = 'Outros'; Evidence = 'Metadados e caminhos internos nao deram evidencia suficiente.' }
}

function Get-ModCatalog {
    param(
        [Parameter(Mandatory)][string]$ActiveDirectory,
        [Parameter(Mandatory)][string]$DisabledDirectory
    )

    $sources = New-Object 'System.Collections.Generic.List[object]'
    $sources.Add([pscustomobject]@{ Path = $ActiveDirectory; State = 'Ativo' })
    if (Test-Path -LiteralPath $DisabledDirectory -PathType Container) {
        $sources.Add([pscustomobject]@{ Path = $DisabledDirectory; State = 'Desativado' })
    }
    foreach ($folder in $managedFolders) {
        $legacyPath = Join-Path $ActiveDirectory $folder
        if (Test-Path -LiteralPath $legacyPath -PathType Container) {
            $sources.Add([pscustomobject]@{ Path = $legacyPath; State = 'Em subpasta (revisar)' })
        }
    }

    $catalog = New-Object 'System.Collections.Generic.List[object]'
    $seenPaths = New-Object 'System.Collections.Generic.HashSet[string]' ([System.StringComparer]::OrdinalIgnoreCase)
    foreach ($source in $sources) {
        try {
            $archives = @(Get-ChildItem -LiteralPath $source.Path -Filter '*.zip' -File -ErrorAction Stop)
        } catch {
            Write-Warning "Nao foi possivel listar '$($source.Path)': $($_.Exception.Message)"
            continue
        }

        foreach ($archive in $archives) {
            if (-not $seenPaths.Add($archive.FullName)) {
                continue
            }

            try {
                $archiveData = Read-ModArchive -Path $archive.FullName
                $recognized = $archiveData.IsReadable -and $archiveData.IsRecognized
                $classification = if ($recognized) {
                    Get-ModClassification `
                        -BaseName $archive.BaseName `
                        -EntryPaths $archiveData.EntryPaths `
                        -Metadata $archiveData.Metadata
                } else {
                    [pscustomobject]@{
                        Category = '-'
                        Evidence = if ($archiveData.IsReadable) {
                            'Nao tem metadados ou estrutura reconhecivel do BeamNG; nao sera movido.'
                        } else {
                            'ZIP invalido ou bloqueado; nao sera movido.'
                        }
                    }
                }

                $catalog.Add([pscustomobject]@{
                    File         = $archive
                    State        = if ($recognized) { $source.State } else { 'Ignorado' }
                    StateKey     = $source.State
                    Category     = $classification.Category
                    Evidence     = $classification.Evidence
                    Recognized   = $recognized
                    IsReadable   = $archiveData.IsReadable
                })
            } catch {
                Write-Warning "Falha ao inspecionar '$($archive.FullName)': $($_.Exception.Message)"
                $catalog.Add([pscustomobject]@{
                    File       = $archive
                    State      = 'Ignorado'
                    StateKey   = $source.State
                    Category   = '-'
                    Evidence   = 'Falha ao ler o ZIP; nao sera movido.'
                    Recognized = $false
                    IsReadable = $false
                })
            }
        }
    }

    @($catalog.ToArray() | Sort-Object -Property { $_.File.Name }, { $_.File.DirectoryName })
}

function Show-ModCatalog {
    param([Parameter(Mandatory)][object[]]$Catalog)

    $indexed = New-Object 'System.Collections.Generic.List[object]'
    for ($index = 0; $index -lt $Catalog.Count; $index++) {
        $item = $Catalog[$index]
        $indexed.Add([pscustomobject]@{
            Number    = $index + 1
            Name      = $item.File.Name
            State     = $item.State
            Folder    = $item.File.DirectoryName
            Category  = $item.Category
            Evidence  = $item.Evidence
            Item      = $item
        })
    }

    $indexed |
        Select-Object Number, Name, State, Folder, Category, Evidence |
        Format-Table -AutoSize -Wrap |
        Out-Host
    $indexed.ToArray()
}

function Read-ModSelection {
    param([Parameter(Mandatory)][object[]]$IndexedCatalog)

    while ($true) {
        $inputText = Read-Host 'Informe numeros separados por virgula ou intervalos (ex.: 1,3,5-7); Enter cancela'
        if ([string]::IsNullOrWhiteSpace($inputText)) {
            return @()
        }
        if ($inputText -notmatch '^\s*\d+(?:\s*-\s*\d+)?(?:\s*,\s*\d+(?:\s*-\s*\d+)?)*\s*$') {
            Write-Warning 'Formato invalido. Use numeros, virgulas e intervalos como 1,3,5-7.'
            continue
        }

        $selectedNumbers = New-Object 'System.Collections.Generic.HashSet[int]'
        $valid = $true
        foreach ($part in ($inputText -split ',')) {
            $bounds = $part.Trim() -split '\s*-\s*'
            try {
                $first = [int]$bounds[0]
                $last = if ($bounds.Count -eq 2) { [int]$bounds[1] } else { $first }
            } catch {
                $valid = $false
                break
            }
            if ($first -lt 1 -or $last -gt $IndexedCatalog.Count -or $last -lt $first) {
                $valid = $false
                break
            }
            for ($number = $first; $number -le $last; $number++) {
                [void]$selectedNumbers.Add($number)
            }
        }
        if (-not $valid) {
            Write-Warning "Selecao fora do intervalo de 1 a $($IndexedCatalog.Count)."
            continue
        }

        $selected = New-Object 'System.Collections.Generic.List[object]'
        foreach ($number in ($selectedNumbers | Sort-Object)) {
            $candidate = $IndexedCatalog[$number - 1].Item
            if ($candidate.Recognized) {
                $selected.Add($candidate)
            } else {
                Write-Warning "Ignorado (nao e um mod ZIP reconhecido): $($candidate.File.Name)"
            }
        }
        return $selected.ToArray()
    }
}

function Invoke-ModStateChange {
    param(
        [Parameter(Mandatory)][object[]]$Candidates,
        [Parameter(Mandatory)][ValidateSet('Ativar', 'Desativar')][string]$Action,
        [Parameter(Mandatory)][string]$ActiveDirectory,
        [Parameter(Mandatory)][string]$DisabledDirectory,
        [bool]$Simulation,
        [scriptblock]$PreviewHandler,
        [scriptblock]$ReportHandler
    )

    $targetDirectory = if ($Action -eq 'Ativar') { $ActiveDirectory } else { $DisabledDirectory }
    $planned = New-Object 'System.Collections.Generic.List[object]'
    foreach ($candidate in $Candidates) {
        $destination = Join-Path $targetDirectory $candidate.File.Name
        $samePath = [string]::Equals(
            [System.IO.Path]::GetFullPath($candidate.File.FullName),
            [System.IO.Path]::GetFullPath($destination),
            [System.StringComparison]::OrdinalIgnoreCase
        )
        $conflict = -not $samePath -and (Test-Path -LiteralPath $destination)
        $planned.Add([pscustomobject]@{
            Item        = $candidate
            Destination = $destination
            Conflict    = $conflict
            SamePath    = $samePath
            Status      = if ($samePath) { 'Ja esta nesse estado' } elseif ($conflict) { 'Conflito: sem alteracao' } else { 'Mover' }
        })
    }

    foreach ($group in ($planned | Where-Object { -not $_.SamePath -and -not $_.Conflict } |
            Group-Object -Property { $_.Destination.ToLowerInvariant() })) {
        if ($group.Count -gt 1) {
            foreach ($entry in $group.Group) {
                $entry.Conflict = $true
                $entry.Status = 'Conflito entre selecionados: sem alteracao'
            }
        }
    }

    $moves = @($planned | Where-Object { -not $_.SamePath -and -not $_.Conflict })
    if ($null -ne $PreviewHandler) {
        $confirmed = [bool](& $PreviewHandler -Planned $planned.ToArray() -Action $Action -Simulation $Simulation)
        if (-not $confirmed) {
            return
        }
    } else {
        Write-Host "`nPrevia - $Action"
        $planned |
            Select-Object @{Name = 'Arquivo'; Expression = { $_.Item.File.Name } },
                          @{Name = 'Estado atual'; Expression = { $_.Item.State } },
                          @{Name = 'Origem'; Expression = { $_.Item.File.DirectoryName } },
                          @{Name = 'Destino'; Expression = { $_.Destination } },
                          Status |
            Format-Table -AutoSize -Wrap |
            Out-Host
    }

    if ($moves.Count -eq 0) {
        $message = 'Nenhuma movimentacao possivel; nada foi alterado.'
        if ($null -ne $ReportHandler) {
            & $ReportHandler -Messages @($message)
        } else {
            Write-Host $message
        }
        return
    }

    if ($Simulation) {
        $messages = New-Object 'System.Collections.Generic.List[string]'
        $messages.Add('Modo simulacao: nenhum arquivo ou pasta sera alterado.')
        foreach ($move in $moves) {
            $messages.Add(("WHATIF: {0} -> {1}" -f $move.Item.File.FullName, $move.Destination))
        }
        if ($null -ne $ReportHandler) {
            & $ReportHandler -Messages $messages.ToArray()
        } else {
            foreach ($message in $messages) {
                Write-Host $message
            }
        }
        return
    }

    if ($null -eq $PreviewHandler) {
        $answer = Read-Host 'Para confirmar estas movimentacoes, digite SIM'
        if ($answer -cne 'SIM') {
            Write-Host 'Cancelado. Nenhum arquivo foi movido.'
            return
        }
    }

    $messages = New-Object 'System.Collections.Generic.List[string]'
    foreach ($move in $moves) {
        try {
            if (-not (Test-Path -LiteralPath $move.Item.File.FullName -PathType Leaf)) {
                throw 'O arquivo de origem nao existe mais.'
            }
            if (Test-Path -LiteralPath $move.Destination) {
                throw 'O destino passou a existir; para evitar sobrescrita, o arquivo foi ignorado.'
            }

            $destinationParent = Split-Path -Parent $move.Destination
            if (-not (Test-Path -LiteralPath $destinationParent -PathType Container)) {
                New-Item -ItemType Directory -Path $destinationParent -ErrorAction Stop |
                    Out-Null
            }
            [System.IO.File]::Move($move.Item.File.FullName, $move.Destination)
            $messages.Add("Concluido: $($move.Item.File.Name)")
        } catch {
            $messages.Add("ERRO: $($move.Item.File.Name): $($_.Exception.Message)")
        }
    }
    if ($null -ne $ReportHandler) {
        & $ReportHandler -Messages $messages.ToArray()
    } else {
        foreach ($message in $messages) {
            if ($message.StartsWith('ERRO: ', [System.StringComparison]::Ordinal)) {
                Write-Warning $message
            } else {
                Write-Host $message
            }
        }
    }
}

function New-ModPlaceholderImage {
    $bitmap = [System.Drawing.Bitmap]::new(40, 40)
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $font = [System.Drawing.Font]::new('Segoe UI', 7.5, [System.Drawing.FontStyle]::Bold)
    $brush = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(107, 114, 128))
    $format = [System.Drawing.StringFormat]::new()
    try {
        $graphics.Clear([System.Drawing.Color]::FromArgb(238, 240, 243))
        $format.Alignment = [System.Drawing.StringAlignment]::Center
        $format.LineAlignment = [System.Drawing.StringAlignment]::Center
        $graphics.DrawString('MOD', $font, $brush, [System.Drawing.RectangleF]::new(0, 0, 40, 40), $format)
    } finally {
        $format.Dispose()
        $brush.Dispose()
        $font.Dispose()
        $graphics.Dispose()
    }

    $bitmap
}

function Get-ModThumbnail {
    param([Parameter(Mandatory)][string]$ArchivePath)

    $archive = $null
    try {
        $archive = [System.IO.Compression.ZipFile]::OpenRead($ArchivePath)
        $imagePattern = '\.(png|jpe?g|gif|bmp|tiff?)$'
        $preferredIconPattern = '(?i)^mod_info/[^/]+/icon[^/]*' + $imagePattern
        $preferredEntries = @(
            $archive.Entries |
                Where-Object { $_.FullName -match $preferredIconPattern }
        )
        $fallbackEntries = @(
            $archive.Entries |
                Where-Object {
                    $_.FullName -match ('(?i)' + $imagePattern) -and
                    $_.FullName -notmatch '/$' -and
                    $_.FullName -notmatch $preferredIconPattern
                }
        )

        foreach ($entry in @($preferredEntries) + @($fallbackEntries)) {
            if ($entry.Length -lt 1 -or $entry.Length -gt 4194304) {
                continue
            }

            $entryStream = $null
            $memoryStream = $null
            $sourceImage = $null
            $thumbnail = $null
            try {
                $entryStream = $entry.Open()
                $memoryStream = New-Object System.IO.MemoryStream
                $entryStream.CopyTo($memoryStream)
                $memoryStream.Position = 0
                $sourceImage = [System.Drawing.Image]::FromStream($memoryStream, $true, $true)
                if ($sourceImage.Width -lt 1 -or $sourceImage.Height -lt 1 -or
                    $sourceImage.Width -gt 4096 -or $sourceImage.Height -gt 4096 -or
                    ($sourceImage.Width * $sourceImage.Height) -gt 16777216) {
                    continue
                }

                $thumbnail = [System.Drawing.Bitmap]::new(40, 40)
                $graphics = [System.Drawing.Graphics]::FromImage($thumbnail)
                try {
                    $graphics.Clear([System.Drawing.Color]::FromArgb(238, 240, 243))
                    $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                    $scale = [Math]::Min(36.0 / $sourceImage.Width, 36.0 / $sourceImage.Height)
                    $width = [Math]::Max(1, [int][Math]::Round($sourceImage.Width * $scale))
                    $height = [Math]::Max(1, [int][Math]::Round($sourceImage.Height * $scale))
                    $left = [int](($thumbnail.Width - $width) / 2)
                    $top = [int](($thumbnail.Height - $height) / 2)
                    $graphics.DrawImage($sourceImage, $left, $top, $width, $height)
                } finally {
                    $graphics.Dispose()
                }
                return $thumbnail
            } catch {
                if ($null -ne $thumbnail) {
                    $thumbnail.Dispose()
                }
            } finally {
                if ($null -ne $sourceImage) {
                    $sourceImage.Dispose()
                }
                if ($null -ne $memoryStream) {
                    $memoryStream.Dispose()
                }
                if ($null -ne $entryStream) {
                    $entryStream.Dispose()
                }
            }
        }
    } catch {
        return $null
    } finally {
        if ($null -ne $archive) {
            $archive.Dispose()
        }
    }

    $null
}

function Show-ModChangePreview {
    param(
        [Parameter(Mandatory)][object]$Owner,
        [Parameter(Mandatory)][object[]]$Planned,
        [Parameter(Mandatory)][string]$Action,
        [bool]$Simulation
    )

    $dialog = New-Object System.Windows.Forms.Form
    $dialog.Text = "Previa - $Action"
    $dialog.StartPosition = 'CenterParent'
    $dialog.Size = [System.Drawing.Size]::new(980, 520)
    $dialog.MinimumSize = [System.Drawing.Size]::new(760, 420)
    $dialog.FormBorderStyle = 'Sizable'
    $dialog.ShowInTaskbar = $false

    $layout = New-Object System.Windows.Forms.TableLayoutPanel
    $layout.Dock = 'Fill'
    $layout.Padding = [System.Windows.Forms.Padding]::new(10)
    $layout.RowCount = 3
    $layout.ColumnCount = 1
    [void]$layout.RowStyles.Add([System.Windows.Forms.RowStyle]::new([System.Windows.Forms.SizeType]::Absolute, 42))
    [void]$layout.RowStyles.Add([System.Windows.Forms.RowStyle]::new([System.Windows.Forms.SizeType]::Percent, 100))
    [void]$layout.RowStyles.Add([System.Windows.Forms.RowStyle]::new([System.Windows.Forms.SizeType]::Absolute, 70))

    $movesCount = @($Planned | Where-Object { -not $_.SamePath -and -not $_.Conflict }).Count
    $instruction = New-Object System.Windows.Forms.Label
    $instruction.Dock = 'Fill'
    $instruction.TextAlign = 'MiddleLeft'
    if ($Simulation) {
        $instruction.Text = 'WhatIf: confira origem, destino e conflitos. Nenhum arquivo sera alterado.'
    } elseif ($movesCount -gt 0) {
        $instruction.Text = "Revise a previa. Para mover os $movesCount arquivo(s), digite exatamente SIM."
    } else {
        $instruction.Text = 'Nenhum arquivo pode ser movido; conflitos e estados atuais estao listados abaixo.'
    }

    $grid = New-Object System.Windows.Forms.DataGridView
    $grid.Dock = 'Fill'
    $grid.ReadOnly = $true
    $grid.AllowUserToAddRows = $false
    $grid.AllowUserToDeleteRows = $false
    $grid.AllowUserToResizeRows = $false
    $grid.RowHeadersVisible = $false
    $grid.AutoSizeColumnsMode = 'Fill'
    $grid.SelectionMode = 'FullRowSelect'
    $grid.MultiSelect = $false
    $grid.Columns.Add('Arquivo', 'Arquivo') | Out-Null
    $grid.Columns.Add('Estado', 'Estado atual') | Out-Null
    $grid.Columns.Add('Origem', 'Origem') | Out-Null
    $grid.Columns.Add('Destino', 'Destino') | Out-Null
    $grid.Columns.Add('Status', 'Resultado') | Out-Null
    $grid.Columns['Arquivo'].FillWeight = 90
    $grid.Columns['Estado'].FillWeight = 65
    $grid.Columns['Origem'].FillWeight = 140
    $grid.Columns['Destino'].FillWeight = 140
    $grid.Columns['Status'].FillWeight = 90
    foreach ($entry in $Planned) {
        $status = $entry.Status
        if ($Simulation -and -not $entry.SamePath -and -not $entry.Conflict) {
            $status = 'WHATIF: simular movimento'
        }
        [void]$grid.Rows.Add(
            $entry.Item.File.Name,
            $entry.Item.State,
            $entry.Item.File.DirectoryName,
            $entry.Destination,
            $status
        )
    }

    $bottom = New-Object System.Windows.Forms.FlowLayoutPanel
    $bottom.Dock = 'Fill'
    $bottom.FlowDirection = 'RightToLeft'
    $bottom.WrapContents = $false
    $bottom.Padding = [System.Windows.Forms.Padding]::new(0, 10, 0, 0)

    $cancelButton = New-Object System.Windows.Forms.Button
    $cancelButton.Text = if ($Simulation -or $movesCount -eq 0) { 'Fechar' } else { 'Cancelar' }
    $cancelButton.Width = 100
    $cancelButton.DialogResult = if ($Simulation -or $movesCount -eq 0) {
        [System.Windows.Forms.DialogResult]::OK
    } else {
        [System.Windows.Forms.DialogResult]::Cancel
    }
    [void]$bottom.Controls.Add($cancelButton)
    $dialog.CancelButton = $cancelButton

    if ($movesCount -gt 0 -and -not $Simulation) {
        $confirmButton = New-Object System.Windows.Forms.Button
        $confirmButton.Text = 'Confirmar'
        $confirmButton.Width = 100
        $confirmButton.Enabled = $false
        [void]$bottom.Controls.Add($confirmButton)

        $confirmation = New-Object System.Windows.Forms.TextBox
        $confirmation.Width = 110
        $confirmation.MaxLength = 3
        [void]$bottom.Controls.Add($confirmation)
        $confirmation.Add_TextChanged({
            $confirmButton.Enabled = $confirmation.Text -ceq 'SIM'
        }.GetNewClosure())
        $confirmButton.Add_Click({
            $dialog.DialogResult = [System.Windows.Forms.DialogResult]::OK
            $dialog.Close()
        }.GetNewClosure())
        $dialog.AcceptButton = $confirmButton
    }

    [void]$layout.Controls.Add($instruction, 0, 0)
    [void]$layout.Controls.Add($grid, 0, 1)
    [void]$layout.Controls.Add($bottom, 0, 2)
    [void]$dialog.Controls.Add($layout)
    try {
        $result = $dialog.ShowDialog($Owner)
        return ($Simulation -or $movesCount -eq 0 -or $result -eq [System.Windows.Forms.DialogResult]::OK)
    } finally {
        $dialog.Dispose()
    }
}

function Show-ModOperationReport {
    param(
        [Parameter(Mandatory)][object]$Owner,
        [Parameter(Mandatory)][string[]]$Messages
    )

    $icon = if (@($Messages | Where-Object { $_.StartsWith('ERRO: ', [System.StringComparison]::Ordinal) }).Count -gt 0) {
        [System.Windows.Forms.MessageBoxIcon]::Warning
    } else {
        [System.Windows.Forms.MessageBoxIcon]::Information
    }
    [void][System.Windows.Forms.MessageBox]::Show(
        $Owner,
        ($Messages -join [Environment]::NewLine),
        'Resultado da operacao',
        [System.Windows.Forms.MessageBoxButtons]::OK,
        $icon
    )
}

function Update-ModGuiGrid {
    param([Parameter(Mandatory)][hashtable]$Ui)

    foreach ($row in $Ui.Grid.Rows) {
        if ($null -ne $row.Tag -and $row.Tag.Recognized) {
            $row.Tag.GuiChecked = [bool]$row.Cells['Selecionado'].Value
        }
    }

    $categoryFilter = [string]$Ui.CategoryFilter.SelectedItem
    $stateFilter = [string]$Ui.StateFilter.SelectedItem
    $searchText = $Ui.SearchBox.Text.Trim()
    $Ui.Grid.Rows.Clear()
    foreach ($item in $Ui.Catalog) {
        if ($categoryFilter -ne 'Todas' -and $item.Category -ne $categoryFilter) {
            continue
        }
        if ($stateFilter -ne 'Todos' -and $item.State -ne $stateFilter) {
            continue
        }
        if (-not [string]::IsNullOrWhiteSpace($searchText) -and
            $item.File.Name.IndexOf($searchText, [System.StringComparison]::OrdinalIgnoreCase) -lt 0) {
            continue
        }

        $rowIndex = $Ui.Grid.Rows.Add(
            [bool]$item.GuiChecked,
            $item.Thumbnail,
            $item.File.Name,
            $item.Category,
            $item.State,
            $item.File.DirectoryName
        )
        $row = $Ui.Grid.Rows[$rowIndex]
        $row.Tag = $item
        $row.Cells['Selecionado'].ReadOnly = -not $item.Recognized
        $row.Cells['Miniatura'].ToolTipText = if ($item.ThumbnailAvailable) {
            'Miniatura lida do ZIP em memoria.'
        } else {
            'Miniatura indisponivel ou invalida; exibindo placeholder.'
        }
        $row.Cells['Origem'].ToolTipText = $item.File.DirectoryName
        switch ($item.State) {
            'Ativo' { $row.Cells['Estado'].Style.ForeColor = [System.Drawing.Color]::FromArgb(30, 123, 52) }
            'Desativado' { $row.Cells['Estado'].Style.ForeColor = [System.Drawing.Color]::FromArgb(107, 114, 128) }
            'Em subpasta (revisar)' { $row.Cells['Estado'].Style.ForeColor = [System.Drawing.Color]::FromArgb(180, 83, 9) }
            'Ignorado' { $row.Cells['Estado'].Style.ForeColor = [System.Drawing.Color]::FromArgb(185, 28, 28) }
        }
        if ($item.GuiConflict) {
            $row.DefaultCellStyle.BackColor = [System.Drawing.Color]::FromArgb(255, 244, 224)
            foreach ($cell in $row.Cells) {
                $cell.ToolTipText = 'Mesmo nome existe na outra pasta'
            }
            $row.Cells['Origem'].ToolTipText = $item.File.DirectoryName
        }
    }

    Update-ModGuiStatus -Ui $Ui
}

function Update-ModGuiStatus {
    param([Parameter(Mandatory)][hashtable]$Ui)

    $selected = @($Ui.Catalog | Where-Object { $_.Recognized -and $_.GuiChecked })
    $Ui.CountLabel.Text = "$($Ui.Grid.Rows.Count) visível(is) | $($selected.Count) selecionado(s)"
    $Ui.ActivateButton.Enabled = @($selected | Where-Object { $_.StateKey -ne 'Ativo' }).Count -gt 0
    $Ui.DeactivateButton.Enabled = @($selected | Where-Object { $_.StateKey -ne 'Desativado' }).Count -gt 0
    $Ui.EmptyLabel.Visible = $Ui.Grid.Rows.Count -eq 0
}

function Reload-ModGuiCatalog {
    param([Parameter(Mandatory)][hashtable]$Ui)

    $Ui.Grid.Rows.Clear()
    foreach ($item in $Ui.Catalog) {
        if ($null -ne $item.Thumbnail -and
            -not [object]::ReferenceEquals($item.Thumbnail, $Ui.Placeholder)) {
            $item.Thumbnail.Dispose()
        }
    }

    $Ui.Catalog = @(Get-ModCatalog -ActiveDirectory $Ui.ActiveDirectory -DisabledDirectory $Ui.DisabledDirectory)
    $nameStates = @{}
    foreach ($item in $Ui.Catalog) {
        if ($item.StateKey -notin @('Ativo', 'Desativado')) {
            continue
        }
        $key = $item.File.Name
        if (-not $nameStates.ContainsKey($key)) {
            $nameStates[$key] = @{}
        }
        $nameStates[$key][$item.StateKey] = $true
    }
    foreach ($item in $Ui.Catalog) {
        $item | Add-Member -NotePropertyName GuiChecked -NotePropertyValue $false -Force
        $statesForName = $nameStates[$item.File.Name]
        $item | Add-Member -NotePropertyName GuiConflict -NotePropertyValue (
            $null -ne $statesForName -and
            $statesForName.ContainsKey('Ativo') -and
            $statesForName.ContainsKey('Desativado')
        ) -Force
        $thumbnail = $null
        if ($item.Recognized) {
            $thumbnail = Get-ModThumbnail -ArchivePath $item.File.FullName
        }
        $item | Add-Member -NotePropertyName ThumbnailAvailable -NotePropertyValue ($null -ne $thumbnail) -Force
        $item | Add-Member -NotePropertyName Thumbnail -NotePropertyValue $(if ($null -ne $thumbnail) { $thumbnail } else { $Ui.Placeholder }) -Force
    }
    Update-ModGuiGrid -Ui $Ui
}

function Start-ModManagerGui {
    param(
        [Parameter(Mandatory)][string]$ActiveDirectory,
        [Parameter(Mandatory)][string]$DisabledDirectory
    )

    if ($null -eq ('BeamNgModGui.DataGridViewWithoutFocusCue' -as [type])) {
        $references = @(
            [System.Windows.Forms.DataGridView].Assembly.Location,
            [System.Drawing.Bitmap].Assembly.Location,
            [System.Runtime.InteropServices.DllImportAttribute].Assembly.Location
        ) | Select-Object -Unique
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace BeamNgModGui
{
    public class DataGridViewWithoutFocusCue : DataGridView
    {
        protected override bool ShowFocusCues { get { return false; } }
    }

    public static class NativeMethods
    {
        [DllImport("user32.dll")]
        public static extern bool SetProcessDPIAware();

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern IntPtr SendMessage(IntPtr handle, int message, IntPtr wParam, string lParam);
    }
}
'@ -ReferencedAssemblies $references
    }
    [void][BeamNgModGui.NativeMethods]::SetProcessDPIAware()
    if (-not [System.Windows.Forms.Application]::RenderWithVisualStyles) {
        [System.Windows.Forms.Application]::EnableVisualStyles()
    }

    $form = New-Object System.Windows.Forms.Form
    $form.Text = 'Gerenciador de mods do BeamNG.drive'
    $form.StartPosition = 'CenterScreen'
    $form.MinimumSize = [System.Drawing.Size]::new(1000, 640)
    $form.Size = [System.Drawing.Size]::new(1180, 760)
    $form.AutoScaleMode = 'Dpi'
    $form.BackColor = [System.Drawing.Color]::FromArgb(245, 246, 248)
    $form.Font = [System.Drawing.Font]::new('Segoe UI', [single]9.5)

    $layout = New-Object System.Windows.Forms.TableLayoutPanel
    $layout.Dock = 'Fill'
    $layout.Padding = [System.Windows.Forms.Padding]::new(12)
    $layout.RowCount = 4
    $layout.ColumnCount = 1
    [void]$layout.RowStyles.Add([System.Windows.Forms.RowStyle]::new([System.Windows.Forms.SizeType]::Absolute, 48))
    [void]$layout.RowStyles.Add([System.Windows.Forms.RowStyle]::new([System.Windows.Forms.SizeType]::Percent, 100))
    [void]$layout.RowStyles.Add([System.Windows.Forms.RowStyle]::new([System.Windows.Forms.SizeType]::Absolute, 46))
    [void]$layout.RowStyles.Add([System.Windows.Forms.RowStyle]::new([System.Windows.Forms.SizeType]::Absolute, 30))

    $filters = New-Object System.Windows.Forms.TableLayoutPanel
    $filters.Dock = 'Fill'
    $filters.ColumnCount = 3
    $filters.RowCount = 1
    $filters.Margin = [System.Windows.Forms.Padding]::Empty
    [void]$filters.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 50))
    [void]$filters.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 26))
    [void]$filters.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 24))

    $searchPanel = New-Object System.Windows.Forms.TableLayoutPanel
    $searchPanel.Dock = 'Fill'
    $searchPanel.ColumnCount = 2
    $searchPanel.RowCount = 1
    $searchPanel.Margin = [System.Windows.Forms.Padding]::new(0, 0, 8, 0)
    [void]$searchPanel.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Absolute, 58))
    [void]$searchPanel.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 100))
    $searchLabel = New-Object System.Windows.Forms.Label
    $searchLabel.Text = 'Buscar'
    $searchLabel.Dock = 'Fill'
    $searchLabel.TextAlign = 'MiddleLeft'
    $searchBox = New-Object System.Windows.Forms.TextBox
    $searchBox.Dock = 'Fill'
    $searchBox.Margin = [System.Windows.Forms.Padding]::new(0, 3, 0, 3)
    [void]$searchPanel.Controls.Add($searchLabel, 0, 0)
    [void]$searchPanel.Controls.Add($searchBox, 1, 0)
    [void]$filters.Controls.Add($searchPanel, 0, 0)

    $categoryPanel = New-Object System.Windows.Forms.TableLayoutPanel
    $categoryPanel.Dock = 'Fill'
    $categoryPanel.ColumnCount = 2
    $categoryPanel.RowCount = 1
    $categoryPanel.Margin = [System.Windows.Forms.Padding]::new(0, 0, 8, 0)
    [void]$categoryPanel.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Absolute, 78))
    [void]$categoryPanel.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 100))
    $categoryLabel = New-Object System.Windows.Forms.Label
    $categoryLabel.Text = 'Categoria'
    $categoryLabel.Dock = 'Fill'
    $categoryLabel.TextAlign = 'MiddleLeft'
    $categoryFilter = New-Object System.Windows.Forms.ComboBox
    $categoryFilter.DropDownStyle = 'DropDownList'
    $categoryFilter.Dock = 'Fill'
    $categoryFilter.Margin = [System.Windows.Forms.Padding]::new(0, 2, 0, 2)
    [void]$categoryFilter.Items.Add('Todas')
    foreach ($category in $categories) {
        [void]$categoryFilter.Items.Add($category)
    }
    $categoryFilter.SelectedIndex = 0
    [void]$categoryPanel.Controls.Add($categoryLabel, 0, 0)
    [void]$categoryPanel.Controls.Add($categoryFilter, 1, 0)
    [void]$filters.Controls.Add($categoryPanel, 1, 0)

    $statePanel = New-Object System.Windows.Forms.TableLayoutPanel
    $statePanel.Dock = 'Fill'
    $statePanel.ColumnCount = 2
    $statePanel.RowCount = 1
    $statePanel.Margin = [System.Windows.Forms.Padding]::Empty
    [void]$statePanel.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Absolute, 58))
    [void]$statePanel.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 100))
    $stateLabel = New-Object System.Windows.Forms.Label
    $stateLabel.Text = 'Estado'
    $stateLabel.Dock = 'Fill'
    $stateLabel.TextAlign = 'MiddleLeft'
    $stateFilter = New-Object System.Windows.Forms.ComboBox
    $stateFilter.DropDownStyle = 'DropDownList'
    $stateFilter.Dock = 'Fill'
    $stateFilter.Margin = [System.Windows.Forms.Padding]::new(0, 2, 0, 2)
    foreach ($state in @('Todos', 'Ativo', 'Desativado', 'Em subpasta (revisar)', 'Ignorado')) {
        [void]$stateFilter.Items.Add($state)
    }
    $stateFilter.SelectedIndex = 0
    [void]$statePanel.Controls.Add($stateLabel, 0, 0)
    [void]$statePanel.Controls.Add($stateFilter, 1, 0)
    [void]$filters.Controls.Add($statePanel, 2, 0)

    $gridPanel = New-Object System.Windows.Forms.Panel
    $gridPanel.Dock = 'Fill'
    $gridPanel.Margin = [System.Windows.Forms.Padding]::Empty
    $grid = New-Object BeamNgModGui.DataGridViewWithoutFocusCue
    $grid.Dock = 'Fill'
    $grid.AllowUserToAddRows = $false
    $grid.AllowUserToDeleteRows = $false
    $grid.AllowUserToResizeRows = $false
    $grid.RowHeadersVisible = $false
    $grid.SelectionMode = 'FullRowSelect'
    $grid.MultiSelect = $false
    $grid.AutoSizeColumnsMode = 'None'
    $grid.RowTemplate.Height = 48
    $grid.ColumnHeadersHeight = 36
    $grid.BorderStyle = 'None'
    $grid.CellBorderStyle = 'SingleHorizontal'
    $grid.BackgroundColor = [System.Drawing.Color]::White
    $grid.EnableHeadersVisualStyles = $false
    $grid.ShowCellToolTips = $true
    $grid.Font = $form.Font
    $grid.DefaultCellStyle.BackColor = [System.Drawing.Color]::White
    $grid.DefaultCellStyle.ForeColor = [System.Drawing.Color]::FromArgb(31, 41, 55)
    $grid.DefaultCellStyle.SelectionBackColor = [System.Drawing.Color]::FromArgb(220, 233, 249)
    $grid.DefaultCellStyle.SelectionForeColor = [System.Drawing.Color]::Black
    $grid.DefaultCellStyle.WrapMode = [System.Windows.Forms.DataGridViewTriState]::False
    $grid.DefaultCellStyle.Padding = [System.Windows.Forms.Padding]::new(6, 3, 6, 3)
    $grid.AlternatingRowsDefaultCellStyle.BackColor = [System.Drawing.Color]::FromArgb(250, 250, 250)
    $grid.ColumnHeadersDefaultCellStyle.BackColor = [System.Drawing.Color]::FromArgb(238, 240, 243)
    $grid.ColumnHeadersDefaultCellStyle.ForeColor = [System.Drawing.Color]::FromArgb(31, 41, 55)
    $grid.ColumnHeadersDefaultCellStyle.Font = [System.Drawing.Font]::new(
        $form.Font,
        [System.Drawing.FontStyle]::Bold
    )
    $grid.ColumnHeadersDefaultCellStyle.SelectionBackColor = [System.Drawing.Color]::FromArgb(238, 240, 243)
    $grid.ColumnHeadersDefaultCellStyle.SelectionForeColor = [System.Drawing.Color]::FromArgb(31, 41, 55)
    $grid.ColumnHeadersBorderStyle = 'None'
    $checkColumn = New-Object System.Windows.Forms.DataGridViewCheckBoxColumn
    $checkColumn.Name = 'Selecionado'
    $checkColumn.HeaderText = ''
    $checkColumn.Width = 40
    $checkColumn.MinimumWidth = 40
    $checkColumn.Resizable = 'False'
    $checkColumn.AutoSizeMode = 'None'
    $checkColumn.DefaultCellStyle.Alignment = 'MiddleCenter'
    [void]$grid.Columns.Add($checkColumn)
    $imageColumn = New-Object System.Windows.Forms.DataGridViewImageColumn
    $imageColumn.Name = 'Miniatura'
    $imageColumn.HeaderText = 'Prévia'
    $imageColumn.ImageLayout = 'Zoom'
    $imageColumn.Width = 64
    $imageColumn.MinimumWidth = 64
    $imageColumn.Resizable = 'False'
    $imageColumn.AutoSizeMode = 'None'
    $imageColumn.DefaultCellStyle.Alignment = 'MiddleCenter'
    [void]$grid.Columns.Add($imageColumn)
    foreach ($column in @(
        @{ Name = 'Nome'; Header = 'Arquivo ZIP'; Width = 260; Min = 220; Mode = 'Fill' },
        @{ Name = 'Categoria'; Header = 'Categoria'; Width = 150; Min = 140; Mode = 'None' },
        @{ Name = 'Estado'; Header = 'Estado'; Width = 165; Min = 155; Mode = 'None' },
        @{ Name = 'Origem'; Header = 'Pasta atual'; Width = 230; Min = 190; Mode = 'None' }
    )) {
        $textColumn = New-Object System.Windows.Forms.DataGridViewTextBoxColumn
        $textColumn.Name = $column.Name
        $textColumn.HeaderText = $column.Header
        $textColumn.MinimumWidth = $column.Min
        $textColumn.Width = $column.Width
        $textColumn.AutoSizeMode = $column.Mode
        $textColumn.ReadOnly = $true
        $textColumn.SortMode = 'Automatic'
        [void]$grid.Columns.Add($textColumn)
    }
    $grid.Columns['Origem'].DefaultCellStyle.WrapMode = [System.Windows.Forms.DataGridViewTriState]::False
    $doubleBufferedProperty = [System.Windows.Forms.DataGridView].GetProperty(
        'DoubleBuffered',
        [System.Reflection.BindingFlags]'Instance,NonPublic'
    )
    $doubleBufferedProperty.SetValue($grid, $true, $null)
    [void]$gridPanel.Controls.Add($grid)
    $emptyLabel = New-Object System.Windows.Forms.Label
    $emptyLabel.Dock = 'Fill'
    $emptyLabel.Text = 'Nenhum item corresponde aos filtros atuais.'
    $emptyLabel.TextAlign = 'MiddleCenter'
    $emptyLabel.ForeColor = [System.Drawing.Color]::FromArgb(107, 114, 128)
    $emptyLabel.BackColor = [System.Drawing.Color]::White
    $emptyLabel.Visible = $false
    [void]$gridPanel.Controls.Add($emptyLabel)
    $emptyLabel.BringToFront()

    $actions = New-Object System.Windows.Forms.FlowLayoutPanel
    $actions.Dock = 'Fill'
    $actions.FlowDirection = 'LeftToRight'
    $actions.WrapContents = $false
    $actions.Margin = [System.Windows.Forms.Padding]::Empty
    $actions.Padding = [System.Windows.Forms.Padding]::new(0, 6, 0, 0)
    $selectVisible = New-Object System.Windows.Forms.Button
    $selectVisible.Text = 'Selecionar visíveis'
    $selectVisible.Size = [System.Drawing.Size]::new(150, 32)
    $deselectVisible = New-Object System.Windows.Forms.Button
    $deselectVisible.Text = 'Desmarcar visíveis'
    $deselectVisible.Size = [System.Drawing.Size]::new(160, 32)
    $activate = New-Object System.Windows.Forms.Button
    $activate.Text = 'Ativar selecionados'
    $activate.Size = [System.Drawing.Size]::new(160, 32)
    $deactivate = New-Object System.Windows.Forms.Button
    $deactivate.Text = 'Desativar selecionados'
    $deactivate.Size = [System.Drawing.Size]::new(175, 32)

    $secondaryBack = [System.Drawing.Color]::White
    $secondaryFore = [System.Drawing.Color]::FromArgb(55, 65, 81)
    $secondaryBorder = [System.Drawing.Color]::FromArgb(203, 213, 225)
    foreach ($button in @($selectVisible, $deselectVisible)) {
        $button.FlatStyle = 'Flat'
        $button.UseVisualStyleBackColor = $false
        $button.BackColor = $secondaryBack
        $button.ForeColor = $secondaryFore
        $button.FlatAppearance.BorderSize = 1
        $button.FlatAppearance.BorderColor = $secondaryBorder
        $button.FlatAppearance.MouseOverBackColor = [System.Drawing.Color]::FromArgb(243, 244, 246)
        $button.FlatAppearance.MouseDownBackColor = [System.Drawing.Color]::FromArgb(229, 231, 235)
        $button.Margin = [System.Windows.Forms.Padding]::new(0, 0, 8, 0)
    }
    foreach ($button in @($activate, $deactivate)) {
        $button.FlatStyle = 'Flat'
        $button.UseVisualStyleBackColor = $false
        $button.ForeColor = [System.Drawing.Color]::White
        $button.FlatAppearance.BorderSize = 0
        $button.Margin = [System.Windows.Forms.Padding]::new(0, 0, 8, 0)
    }
    $activate.BackColor = [System.Drawing.Color]::FromArgb(37, 99, 235)
    $activate.FlatAppearance.MouseOverBackColor = [System.Drawing.Color]::FromArgb(29, 78, 216)
    $activate.FlatAppearance.MouseDownBackColor = [System.Drawing.Color]::FromArgb(30, 64, 175)
    $deactivate.BackColor = [System.Drawing.Color]::FromArgb(71, 85, 105)
    $deactivate.FlatAppearance.MouseOverBackColor = [System.Drawing.Color]::FromArgb(51, 65, 85)
    $deactivate.FlatAppearance.MouseDownBackColor = [System.Drawing.Color]::FromArgb(30, 41, 59)
    $activate.Add_EnabledChanged({
        if ($activate.Enabled) {
            $activate.BackColor = [System.Drawing.Color]::FromArgb(37, 99, 235)
            $activate.ForeColor = [System.Drawing.Color]::White
        } else {
            $activate.BackColor = [System.Drawing.Color]::FromArgb(209, 213, 219)
            $activate.ForeColor = [System.Drawing.Color]::FromArgb(107, 114, 128)
        }
    }.GetNewClosure())
    $deactivate.Add_EnabledChanged({
        if ($deactivate.Enabled) {
            $deactivate.BackColor = [System.Drawing.Color]::FromArgb(71, 85, 105)
            $deactivate.ForeColor = [System.Drawing.Color]::White
        } else {
            $deactivate.BackColor = [System.Drawing.Color]::FromArgb(209, 213, 219)
            $deactivate.ForeColor = [System.Drawing.Color]::FromArgb(107, 114, 128)
        }
    }.GetNewClosure())
    $activate.Enabled = $false
    $deactivate.Enabled = $false

    $statusBar = New-Object System.Windows.Forms.TableLayoutPanel
    $statusBar.Dock = 'Fill'
    $statusBar.ColumnCount = 2
    $statusBar.RowCount = 1
    $statusBar.Margin = [System.Windows.Forms.Padding]::Empty
    $statusBar.Padding = [System.Windows.Forms.Padding]::new(8, 0, 8, 0)
    $statusBar.BackColor = [System.Drawing.Color]::FromArgb(238, 240, 243)
    [void]$statusBar.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 50))
    [void]$statusBar.ColumnStyles.Add([System.Windows.Forms.ColumnStyle]::new([System.Windows.Forms.SizeType]::Percent, 50))
    $countLabel = New-Object System.Windows.Forms.Label
    $countLabel.Dock = 'Fill'
    $countLabel.TextAlign = 'MiddleLeft'
    $simulationLabel = New-Object System.Windows.Forms.Label
    $simulationLabel.Dock = 'Fill'
    $simulationLabel.TextAlign = 'MiddleRight'
    $simulationLabel.ForeColor = [System.Drawing.Color]::FromArgb(180, 83, 9)
    $simulationLabel.Text = 'Modo simulação (-WhatIf): nenhuma alteração será feita'
    $simulationLabel.Visible = [bool]$WhatIf
    [void]$statusBar.Controls.Add($countLabel, 0, 0)
    [void]$statusBar.Controls.Add($simulationLabel, 1, 0)

    [void]$layout.Controls.Add($filters, 0, 0)
    [void]$layout.Controls.Add($gridPanel, 0, 1)
    [void]$layout.Controls.Add($actions, 0, 2)
    [void]$layout.Controls.Add($statusBar, 0, 3)
    [void]$form.Controls.Add($layout)
    foreach ($button in @($selectVisible, $deselectVisible, $activate, $deactivate)) {
        [void]$actions.Controls.Add($button)
    }
    $ui = @{
        Form = $form
        Grid = $grid
        Catalog = @()
        Placeholder = New-ModPlaceholderImage
        ActiveDirectory = $ActiveDirectory
        DisabledDirectory = $DisabledDirectory
        SearchBox = $searchBox
        CategoryFilter = $categoryFilter
        StateFilter = $stateFilter
        CountLabel = $countLabel
        Simulation = [bool]$WhatIf
        SimulationLabel = $simulationLabel
        EmptyLabel = $emptyLabel
        ActivateButton = $activate
        DeactivateButton = $deactivate
    }
    $updateGrid = (Get-Command -Name Update-ModGuiGrid -CommandType Function).ScriptBlock
    $updateStatus = (Get-Command -Name Update-ModGuiStatus -CommandType Function).ScriptBlock
    $reloadCatalog = (Get-Command -Name Reload-ModGuiCatalog -CommandType Function).ScriptBlock
    $invokeStateChange = (Get-Command -Name Invoke-ModStateChange -CommandType Function).ScriptBlock
    $showPreview = (Get-Command -Name Show-ModChangePreview -CommandType Function).ScriptBlock
    $showReport = (Get-Command -Name Show-ModOperationReport -CommandType Function).ScriptBlock

    $refreshHandler = {
        & $updateGrid -Ui $ui
    }.GetNewClosure()
    $searchBox.Add_TextChanged($refreshHandler)
    $categoryFilter.Add_SelectedIndexChanged($refreshHandler)
    $stateFilter.Add_SelectedIndexChanged($refreshHandler)
    $searchBox.Add_HandleCreated({
        [void][BeamNgModGui.NativeMethods]::SendMessage(
            $ui.SearchBox.Handle,
            0x1501,
            [IntPtr]::Zero,
            'Buscar pelo nome do ZIP...'
        )
    }.GetNewClosure())
    $grid.Add_CurrentCellDirtyStateChanged({
        if ($ui.Grid.IsCurrentCellDirty) {
            [void]$ui.Grid.CommitEdit([System.Windows.Forms.DataGridViewDataErrorContexts]::Commit)
        }
    }.GetNewClosure())
    $grid.Add_CellValueChanged({
        param($Sender, $EventArgs)
        if ($EventArgs.RowIndex -ge 0 -and $EventArgs.ColumnIndex -eq 0) {
            $row = $ui.Grid.Rows[$EventArgs.RowIndex]
            if ($null -ne $row.Tag -and $row.Tag.Recognized) {
                $row.Tag.GuiChecked = [bool]$row.Cells['Selecionado'].Value
                & $updateStatus -Ui $ui
            }
        }
    }.GetNewClosure())
    $selectVisible.Add_Click({
        foreach ($row in $ui.Grid.Rows) {
            if ($null -ne $row.Tag -and $row.Tag.Recognized) {
                $row.Cells['Selecionado'].Value = $true
                $row.Tag.GuiChecked = $true
            }
        }
        & $updateGrid -Ui $ui
    }.GetNewClosure())
    $deselectVisible.Add_Click({
        foreach ($row in $ui.Grid.Rows) {
            if ($null -ne $row.Tag -and $row.Tag.Recognized) {
                $row.Cells['Selecionado'].Value = $false
                $row.Tag.GuiChecked = $false
            }
        }
        & $updateGrid -Ui $ui
    }.GetNewClosure())

    $runAction = {
        param([string]$Action)
        try {
            & $updateGrid -Ui $ui
            $candidates = @(
                $ui.Catalog |
                    Where-Object {
                        $_.Recognized -and $_.GuiChecked -and
                        (($Action -eq 'Ativar' -and $_.StateKey -ne 'Ativo') -or
                         ($Action -eq 'Desativar' -and $_.StateKey -ne 'Desativado'))
                    }
            )
            if ($candidates.Count -eq 0) {
                [void][System.Windows.Forms.MessageBox]::Show(
                    $ui.Form,
                    'Nao ha mods selecionados que possam receber essa acao.',
                    'Nenhuma movimentacao',
                    [System.Windows.Forms.MessageBoxButtons]::OK,
                    [System.Windows.Forms.MessageBoxIcon]::Information
                )
                return
            }

            $previewHandler = {
                param($Planned, $Action, $Simulation)
                & $showPreview -Owner $ui.Form -Planned $Planned -Action $Action -Simulation:$Simulation
            }.GetNewClosure()
            $reportHandler = {
                param([string[]]$Messages)
                & $showReport -Owner $ui.Form -Messages $Messages
            }.GetNewClosure()
            & $invokeStateChange `
                -Candidates $candidates `
                -Action $Action `
                -ActiveDirectory $ui.ActiveDirectory `
                -DisabledDirectory $ui.DisabledDirectory `
                -Simulation:$WhatIf `
                -PreviewHandler $previewHandler `
                -ReportHandler $reportHandler
            & $reloadCatalog -Ui $ui
        } catch {
            & $showReport -Owner $ui.Form -Messages @("ERRO: $($_.Exception.Message)")
        }
    }.GetNewClosure()
    $activate.Add_Click({ & $runAction 'Ativar' }.GetNewClosure())
    $deactivate.Add_Click({ & $runAction 'Desativar' }.GetNewClosure())
    $grid.Add_CellFormatting({
        param($Sender, $EventArgs)
        if ($EventArgs.RowIndex -lt 0 -or $EventArgs.ColumnIndex -ne $ui.Grid.Columns['Origem'].Index) {
            return
        }
        $fullPath = [string]$EventArgs.Value
        if ([string]::IsNullOrEmpty($fullPath)) {
            return
        }
        $availableWidth = [Math]::Max(24, $ui.Grid.Columns['Origem'].Width - 20)
        if ([System.Windows.Forms.TextRenderer]::MeasureText($fullPath, $ui.Grid.Font).Width -le $availableWidth) {
            return
        }

        $low = 0
        $high = [Math]::Max(0, $fullPath.Length - 3)
        $best = '...'
        while ($low -le $high) {
            $kept = [int][Math]::Floor(($low + $high) / 2)
            $leftCount = [int][Math]::Ceiling($kept / 2.0)
            $rightCount = $kept - $leftCount
            $candidate = $fullPath.Substring(0, $leftCount) + '...' +
                $(if ($rightCount -gt 0) { $fullPath.Substring($fullPath.Length - $rightCount) } else { '' })
            if ([System.Windows.Forms.TextRenderer]::MeasureText($candidate, $ui.Grid.Font).Width -le $availableWidth) {
                $best = $candidate
                $low = $kept + 1
            } else {
                $high = $kept - 1
            }
        }
        $EventArgs.Value = $best
        $EventArgs.FormattingApplied = $true
    }.GetNewClosure())

    try {
        Reload-ModGuiCatalog -Ui $ui
        [void]$form.ShowDialog()
    } finally {
        $grid.Rows.Clear()
        foreach ($item in $ui.Catalog) {
            if ($null -ne $item.Thumbnail -and
                -not [object]::ReferenceEquals($item.Thumbnail, $ui.Placeholder)) {
                $item.Thumbnail.Dispose()
            }
        }
        $ui.Placeholder.Dispose()
        $form.Dispose()
    }
}

function Start-ModManager {
    $activeDirectory = Resolve-ModsDirectory -RequestedPath $ModsPath
    if ([string]::IsNullOrWhiteSpace($activeDirectory)) {
        Write-Host 'Nenhuma pasta foi escolhida. Encerrando sem alteracoes.'
        return
    }

    $disabledDirectory = Resolve-DisabledDirectory `
        -ActiveDirectory $activeDirectory `
        -RequestedPath $DisabledPath
    if ([string]::IsNullOrWhiteSpace($disabledDirectory)) {
        return
    }

    if ($Gui) {
        Start-ModManagerGui -ActiveDirectory $activeDirectory -DisabledDirectory $disabledDirectory
        return
    }

    Write-Host "Pasta ativa (ZIPs diretamente nela): $activeDirectory"
    Write-Host "Pasta de desativados (fora da pasta ativa): $disabledDirectory"
    Write-Host 'ZIPs em subpastas internas serao marcados para revisao; eles nao sao presumidos ativos.'

    while ($true) {
        $catalog = @(Get-ModCatalog -ActiveDirectory $activeDirectory -DisabledDirectory $disabledDirectory)
        if ($catalog.Count -eq 0) {
            Write-Host 'Nenhum arquivo ZIP encontrado na raiz, no armazenamento desativado ou nas subpastas de categorias reconhecidas.'
            return
        }

        $indexed = @(Show-ModCatalog -Catalog $catalog)
        Write-Host ''
        Write-Host '[1] Ativar mod(s) selecionado(s)'
        Write-Host '[2] Desativar mod(s) selecionado(s)'
        Write-Host '[3] Ativar todos os desativados e itens em subpastas'
        Write-Host '[4] Desativar todos os mods ativos'
        Write-Host '[0] Sair'

        $choice = Read-Host 'Escolha uma opcao'
        switch ($choice) {
            '0' {
                Write-Host 'Encerrado.'
                return
            }
            '1' {
                $selected = @(Read-ModSelection -IndexedCatalog $indexed)
                $selected = @($selected | Where-Object { $_.StateKey -ne 'Ativo' })
                if ($selected.Count -gt 0) {
                    Invoke-ModStateChange -Candidates $selected -Action 'Ativar' -ActiveDirectory $activeDirectory -DisabledDirectory $disabledDirectory -Simulation:$WhatIf
                } else {
                    Write-Host 'Nenhum mod selecionado para ativacao.'
                }
            }
            '2' {
                $selected = @(Read-ModSelection -IndexedCatalog $indexed)
                $selected = @($selected | Where-Object { $_.StateKey -ne 'Desativado' })
                if ($selected.Count -gt 0) {
                    Invoke-ModStateChange -Candidates $selected -Action 'Desativar' -ActiveDirectory $activeDirectory -DisabledDirectory $disabledDirectory -Simulation:$WhatIf
                } else {
                    Write-Host 'Selecione mods ativos ou em subpastas para desativar.'
                }
            }
            '3' {
                $candidates = @($catalog | Where-Object { $_.Recognized -and $_.StateKey -ne 'Ativo' })
                if ($candidates.Count -gt 0) {
                    Invoke-ModStateChange -Candidates $candidates -Action 'Ativar' -ActiveDirectory $activeDirectory -DisabledDirectory $disabledDirectory -Simulation:$WhatIf
                } else {
                    Write-Host 'Nao ha mods desativados ou em subpastas para ativar.'
                }
            }
            '4' {
                $candidates = @($catalog | Where-Object { $_.Recognized -and $_.StateKey -eq 'Ativo' })
                if ($candidates.Count -gt 0) {
                    Invoke-ModStateChange -Candidates $candidates -Action 'Desativar' -ActiveDirectory $activeDirectory -DisabledDirectory $disabledDirectory -Simulation:$WhatIf
                } else {
                    Write-Host 'Nao ha mods ativos para desativar.'
                }
            }
            default {
                Write-Warning 'Opcao invalida.'
            }
        }
    }
}

try {
    Start-ModManager
} catch {
    Write-Warning "O organizador encontrou um erro e encerrou sem continuar: $($_.Exception.Message)"
}
