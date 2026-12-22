#Requires -Version 7.0
<#
.SYNOPSIS
Shows what each news source contributed, and how much the morning archive grew.

.DESCRIPTION
Reads the private source record (.source_log-*.jsonl) and the kept morning archives
(.archive_history\) in an output folder. It only reads.

Days are calendar days in Swedish time. An article counts once, in the first archive that
contains it. A day with a missing or damaged record is shown as unknown, never as zero.

The classes file is JSON and says which sources are new. Its optional baseline names the days
whose source settings count as the original ones:

  {
    "baseline": { "from": "2026-12-28", "to": "2027-01-03" },
    "sources": {
      "some-feed":   { "class": "unchanged" },
      "some-search": { "class": "repaired", "replaces": "old-search" },
      "other-feed":  { "class": "new" }
    }
  }

.EXAMPLE
.\scripts\Show-SourceReport.ps1 -OutputDirectory output -From 2027-01-11 -To 2027-01-24 -Classes C:\private\classes.json
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][datetime]$From,
    [Parameter(Mandatory)][datetime]$To,
    [Parameter(Mandatory)][string]$Classes,
    # Return the figures as an object instead of printing them.
    [switch]$PassThru
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$swedishTime = [TimeZoneInfo]::FindSystemTimeZoneById('Europe/Stockholm')
$invariant = [cultureinfo]::InvariantCulture

function Get-SwedishDay([datetime]$Instant) {
    [TimeZoneInfo]::ConvertTimeFromUtc($Instant.ToUniversalTime(), $swedishTime).ToString('yyyy-MM-dd', $invariant)
}

function Get-ArticleKey([string]$Url) {
    # Stored addresses are already in the record's form, apart from a fragment.
    ($Url -split '#', 2)[0]
}

function Read-Classes([string]$Path) {
    $file = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json -AsHashtable -DateKind String
    $known = 'unchanged', 'repaired', 'new'
    foreach ($id in $file['sources'].Keys) {
        if ($file['sources'][$id]['class'] -cnotin $known) {
            throw "Source '$id' in $Path needs a class: $($known -join ', ')."
        }
    }
    $file
}

function Read-Record([string]$Directory) {
    $lines = [Collections.Generic.List[object]]::new()
    $damagedDays = [Collections.Generic.HashSet[string]]::new()
    $damaged = 0
    $months = [Collections.Generic.HashSet[string]]::new()
    $files = Get-ChildItem -LiteralPath $Directory -Filter '.source_log-*.jsonl' -File -Force | Sort-Object Name
    foreach ($file in $files) {
        $month = $file.BaseName.Substring($file.BaseName.Length - 7)
        [void]$months.Add($month)
        $lastDay = "$month-01"
        $afterDamage = $false
        foreach ($text in [IO.File]::ReadLines($file.FullName)) {
            if (-not $text.Trim()) { continue }
            try {
                $line = $text | ConvertFrom-Json -AsHashtable -DateKind String
                $at = [datetimeoffset]::Parse($line['at'], $invariant).UtcDateTime
                if (-not $line['line'] -or -not $line['run']) { throw 'incomplete line' }
            } catch {
                # Its own day is unreadable, so the days on both sides are in doubt.
                $damaged++
                [void]$damagedDays.Add($lastDay)
                $afterDamage = $true
                continue
            }
            $line['day'] = Get-SwedishDay $at
            $line['month'] = $month
            $line['order'] = $lines.Count
            $lastDay = $line['day']
            if ($afterDamage) {
                [void]$damagedDays.Add($lastDay)
                $afterDamage = $false
            }
            $lines.Add($line)
        }
    }
    @{ Lines = $lines; DamagedDays = $damagedDays; Damaged = $damaged; Months = $months }
}

function Read-Archive([IO.FileInfo]$File) {
    $documents = [Collections.Generic.List[object]]::new()
    $block = $null
    $url = $null
    $inHeader = $false
    $stated = $null
    $inIndex = $false
    foreach ($line in [IO.File]::ReadAllText($File.FullName).Split("`n")) {
        if ($line -ceq '===== DOC START =====') {
            $block = [Text.StringBuilder]::new()
            $url = $null
            $inHeader = $true
        } elseif ($line -ceq '===== DOC END =====' -and $null -ne $block) {
            $text = $block.ToString()
            $documents.Add(@{
                    Key = Get-ArticleKey $url
                    Words = [regex]::Matches($text, '\S+').Count
                    Characters = $text.Length - [regex]::Matches($text, '[\uDC00-\uDFFF]').Count
                })
            $block = $null
        } elseif ($null -ne $block) {
            if ($line -eq '') { $inHeader = $false }
            if ($inHeader -and $line.StartsWith('url: ')) { $url = $line.Substring(5) }
            [void]$block.Append($line).Append("`n")
        } elseif ($line -ceq '===== ARCHIVE INDEX =====') {
            $inIndex = $true
        } elseif ($inIndex -and $line -match '^doc_count: (\d+)$') {
            $stated = [int]$Matches[1]
        } elseif ($line -ceq '===== INDEX END =====') {
            $inIndex = $false
        }
    }
    # Names end in the window's end, and a number if that end was used before.
    $end = $null
    $number = 1
    if ($File.BaseName -match '-(\d{8}T\d{6}\.\d{3}Z)(?:-(?<number>\d+))?$') {
        $end = $Matches[1]
        if ($Matches.ContainsKey('number')) { $number = [int]$Matches['number'] }
    }
    @{
        Name = $File.Name
        End = $end
        Number = $number
        Documents = $documents
        Complete = $null -ne $end -and $null -ne $stated -and $stated -eq $documents.Count -and -not $inIndex
    }
}

function Get-WindowEnd($RunEnd) {
    if (-not $RunEnd['until_utc']) { return $null }
    [datetimeoffset]::Parse($RunEnd['until_utc'], $invariant).UtcDateTime.ToString('yyyyMMdd\THHmmss.fff\Z', $invariant)
}

function Add-ToSet([hashtable]$Table, [string]$Key, [string]$Value) {
    if (-not $Table.ContainsKey($Key)) {
        $Table[$Key] = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    }
    [void]$Table[$Key].Add($Value)
}

function New-CaseSensitiveTable {
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('PSUseLiteralInitializerForHashtable', '', Justification = 'Addresses are case-sensitive.')]
    param()
    [hashtable]::new([StringComparer]::Ordinal)
}

$fromDay = $From.ToString('yyyy-MM-dd', $invariant)
$toDay = $To.ToString('yyyy-MM-dd', $invariant)
if ($toDay -lt $fromDay) { throw 'To is before From.' }
$classFile = Read-Classes $Classes
$record = Read-Record $OutputDirectory
$lines = $record.Lines
$notes = [Collections.Generic.List[string]]::new()
function Test-InPeriod($Line) { $Line['day'] -ge $fromDay -and $Line['day'] -le $toDay }

# --- Source classes, checked against the recorded settings -------------------------------------

$baseline = $classFile['baseline']
$settings = New-CaseSensitiveTable
$baselineSettings = New-CaseSensitiveTable
$runs = [ordered]@{}
foreach ($line in $lines) {
    if ($line['line'] -eq 'run_start') {
        $runs[$line['run']] = @{ Day = $line['day']; Kind = $line['kind']; End = $null }
        $inBaseline = $baseline -and $line['day'] -ge $baseline['from'] -and $line['day'] -le $baseline['to']
        foreach ($source in @($line['sources'])) {
            if (-not $source) { continue }
            if (Test-InPeriod $line) { Add-ToSet $settings $source['id'] $source['fingerprint'] }
            if ($inBaseline) { Add-ToSet $baselineSettings $source['id'] $source['fingerprint'] }
        }
    } elseif ($line['line'] -eq 'run_end' -and $runs.Contains($line['run'])) {
        $runs[$line['run']].End = $line
    }
}
$class = New-CaseSensitiveTable
$sourceIds = @($lines | Where-Object { $_['line'] -in 'poll', 'link' } | ForEach-Object { $_['source'] }) +
    @($settings.Keys) + @($classFile['sources'].Keys) | Sort-Object -Unique -CaseSensitive
foreach ($id in $sourceIds) {
    $entry = $classFile['sources'][$id]
    $class[$id] = if ($entry) { $entry['class'] } else { 'unknown' }
    if (-not $entry) { $notes.Add("$id is not in the classes file, so its class is unknown.") }
    if ($class[$id] -ne 'unchanged') { continue }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($table in $settings, $baselineSettings) {
        if ($table.ContainsKey($id)) { $seen.UnionWith($table[$id]) }
    }
    if ($seen.Count -gt 1) {
        $class[$id] = 'unknown'
        $notes.Add("$id is listed as unchanged, but its settings changed.")
    } elseif ($baseline -and $settings.ContainsKey($id) -and -not $baselineSettings.ContainsKey($id)) {
        $class[$id] = 'unknown'
        $notes.Add("$id is listed as unchanged, but was not in the baseline.")
    }
}
if (-not $baseline) {
    $notes.Add('The classes file names no baseline, so only setting changes within the period are caught.')
}

# --- Join offers, downloads and articles -------------------------------------------------------

$offers = New-CaseSensitiveTable      # link key -> offers that could have brought the article
$trialOffers = New-CaseSensitiveTable # source -> link keys
$spellings = New-CaseSensitiveTable   # link key -> addresses that share it
$linkKeys = New-CaseSensitiveTable    # article key -> link keys that led to it
$firstSaved = New-CaseSensitiveTable  # article key -> first saving download
$lastText = New-CaseSensitiveTable    # article key -> last readability outcome
foreach ($line in $lines) {
    $key = $line['key']
    if ($line['line'] -in 'link', 'intake', 'download') { Add-ToSet $spellings $key $line['url'].TrimEnd('/') }
    switch ($line['line']) {
        'link' {
            if ($line['outcome'] -eq 'trial') {
                if (Test-InPeriod $line) { Add-ToSet $trialOffers $line['source'] $key }
                break
            }
            if (-not $offers.ContainsKey($key)) { $offers[$key] = [Collections.Generic.List[object]]::new() }
            $offers[$key].Add($line)
        }
        'download' {
            if ($line['outcome'] -ne 'saved') { break }
            Add-ToSet $linkKeys $line['archive_key'] $key
            if (-not $firstSaved.ContainsKey($line['archive_key'])) { $firstSaved[$line['archive_key']] = $line }
        }
        'text' { $lastText[$line['archive_key']] = $line['outcome'] }
    }
}

# Which sources get credit for an article, and whether it proves anything about the new ones.
function Get-Credit([string]$ArticleKey, [int]$Before) {
    $credited = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $group = 'unclear'
    if (-not $linkKeys.ContainsKey($ArticleKey)) { return @{ Group = $group; Sources = $credited } }
    $ambiguous = $false
    $unchanged = $false
    $heldBack = $false
    $unknown = $false
    foreach ($key in $linkKeys[$ArticleKey]) {
        if ($spellings[$key].Count -gt 1) { $ambiguous = $true }
        if (-not $offers.ContainsKey($key)) { continue }
        foreach ($offer in $offers[$key]) {
            if ($offer['order'] -ge $Before) { continue }
            [void]$credited.Add($offer['source'])
            switch ($class[$offer['source']]) {
                'unknown' { $unknown = $true }
                'unchanged' { if ($offer['outcome'] -eq 'held_back') { $heldBack = $true } else { $unchanged = $true } }
            }
        }
    }
    if ($ambiguous) {
        $credited.Clear()
    } elseif ($unchanged) {
        $group = 'unchanged'
    } elseif ($credited.Count -and -not $unknown) {
        $group = if ($heldBack) { 'held_back_by_unchanged' } else { 'only_added' }
    }
    @{ Group = $group; Sources = $credited }
}

# --- Archives, matched to the runs that published them -----------------------------------------

$historyFolder = Join-Path $OutputDirectory '.archive_history'
$archives = @(if (Test-Path -LiteralPath $historyFolder) {
        Get-ChildItem -LiteralPath $historyFolder -Filter '*.md' -File -Force | ForEach-Object { Read-Archive $_ }
    })
$archives = @($archives | Sort-Object { $_.End }, { $_.Number })
$publishers = @{} # window end -> the runs that published it, in order
$missingCopyDays = [Collections.Generic.HashSet[string]]::new()
$morningRuns = @($runs.Values | Where-Object { $_.Kind -eq 'morning' })
$publishing = $morningRuns | Where-Object { $_.End -and $_.End['status'] -eq 'exported' } |
    Group-Object { Get-WindowEnd $_.End }
foreach ($group in $publishing) {
    $copies = @($archives | Where-Object { $_.End -eq $group.Name -and $_.Complete })
    $publishers[$group.Name] = @($group.Group)
    if ($copies.Count -lt $group.Count) {
        foreach ($run in $group.Group) {
            [void]$missingCopyDays.Add($run.Day)
            $notes.Add("The archive published on $($run.Day) has no complete kept copy.")
        }
    }
}

$archived = New-CaseSensitiveTable # article key -> first archive that contains it
foreach ($archive in $archives) {
    if (-not $archive.End) {
        $notes.Add("$($archive.Name) in the archive history has no window end in its name and is left out.")
        continue
    }
    $publisher = $publishers[$archive.End]
    if ($publisher -and $archive.Number -le $publisher.Count) {
        $day = $publisher[$archive.Number - 1].Day
        $order = $publisher[$archive.Number - 1].End['order']
    } else {
        $day = Get-SwedishDay ([datetime]::ParseExact($archive.End, 'yyyyMMdd\THHmmss.fff\Z', $invariant, 'AssumeUniversal, AdjustToUniversal'))
        $order = [int]::MaxValue
        if ($day -ge $fromDay -and $day -le $toDay) {
            [void]$missingCopyDays.Add($day)
            $notes.Add("$($archive.Name) belongs to no recorded run.")
        }
    }
    foreach ($document in $archive.Documents) {
        if (-not $archived.ContainsKey($document.Key)) {
            $archived[$document.Key] = @{ Day = $day; Order = $order; Words = $document.Words; Characters = $document.Characters }
        }
    }
}

# --- Days --------------------------------------------------------------------------------------

$measures = 'Saved', 'Documents', 'Words', 'Characters'
$groups = 'unchanged', 'only_added', 'held_back_by_unchanged', 'unclear'
$firstRecordedDay = if ($lines.Count) { $lines[0]['day'] } else { $null }
$lastRecordedDay = if ($lines.Count) { ($lines | ForEach-Object { $_['day'] } | Measure-Object -Maximum).Maximum } else { $null }
$days = [ordered]@{}
for ($date = $From.Date; $date -le $To.Date; $date = $date.AddDays(1)) {
    $day = $date.ToString('yyyy-MM-dd', $invariant)
    $mornings = @($morningRuns | Where-Object { $_.Day -eq $day })
    $successful = @($mornings | Where-Object { $_.End -and $_.End['status'] -in 'exported', 'nothing_new' })
    $unended = @($runs.Values | Where-Object { $_.Day -eq $day -and -not $_.End })
    $status = if (-not $firstRecordedDay -or $day -lt $firstRecordedDay -or $day -gt $lastRecordedDay -or
        -not $record.Months.Contains($day.Substring(0, 7)) -or
        $record.DamagedDays.Contains($day) -or $missingCopyDays.Contains($day)) {
        'unknown'
    } elseif ($successful.Count) {
        'complete'
    } elseif ($unended.Count) {
        'unknown'
    } elseif ($mornings.Count) {
        'failed'
    } else {
        'skipped'
    }
    $entry = @{ Day = $day; Status = $status }
    foreach ($measure in $measures) {
        $entry[$measure] = @{}
        foreach ($group in $groups) { $entry[$measure][$group] = 0 }
    }
    $days[$day] = $entry
}

$added = New-CaseSensitiveTable # source -> archived articles no unchanged source had offered
$inArchive = New-CaseSensitiveTable
foreach ($key in $firstSaved.Keys) {
    $line = $firstSaved[$key]
    if ($days.Contains($line['day'])) {
        $days[$line['day']].Saved[(Get-Credit $key $line['order']).Group]++
    }
}
foreach ($key in $archived.Keys) {
    $article = $archived[$key]
    if (-not $days.Contains($article.Day)) { continue }
    $credit = Get-Credit $key $article.Order
    $entry = $days[$article.Day]
    $entry.Documents[$credit.Group]++
    $entry.Words[$credit.Group] += $article.Words
    $entry.Characters[$credit.Group] += $article.Characters
    foreach ($source in $credit.Sources) {
        Add-ToSet $inArchive $source $key
        if ($credit.Group -eq 'only_added') { Add-ToSet $added $source $key }
    }
}

# --- Growth: what new and repaired sources add on top of the unchanged ones --------------------

function Get-Growth([object[]]$CountedDays) {
    $growth = [ordered]@{}
    foreach ($measure in $measures) {
        $sum = @{}
        foreach ($group in $groups) {
            $sum[$group] = ($CountedDays | ForEach-Object { $_[$measure][$group] } | Measure-Object -Sum).Sum ?? 0
        }
        $possible = $sum['only_added'] + $sum['held_back_by_unchanged'] + $sum['unclear']
        $total = $possible + $sum['unchanged']
        $growth[$measure] = [pscustomobject]@{
            PerDay = if ($CountedDays.Count) { [math]::Round($total / $CountedDays.Count, 1) } else { $null }
            # The lowest value counts only proven additions, the highest everything not proven unchanged.
            LowPercent = if ($sum['unchanged']) { [math]::Round(100 * $sum['only_added'] / $sum['unchanged'], 1) } else { $null }
            HighPercent = if ($sum['unchanged']) { [math]::Round(100 * $possible / $sum['unchanged'], 1) } else { $null }
        }
    }
    [pscustomobject]$growth
}

$counted = @($days.Values | Where-Object { $_.Status -ne 'unknown' })
$lastSeven = @($counted | Select-Object -Last 7)

# --- Sources -----------------------------------------------------------------------------------

$bySource = New-CaseSensitiveTable
foreach ($id in $sourceIds) {
    $bySource[$id] = @{ Offered = @{}; Blocked = @{}; Refused = 0 }
}
$downloads = New-CaseSensitiveTable # link key -> last outcome in the period, and its place
foreach ($line in $lines) {
    if (-not (Test-InPeriod $line)) { continue }
    switch ($line['line']) {
        'link' {
            if ($line['outcome'] -eq 'trial') { break }
            $offered = $bySource[$line['source']].Offered
            if ($line['outcome'] -ne 'held_back' -or -not $offered.ContainsKey($line['key'])) {
                $offered[$line['key']] = $line['outcome']
            }
        }
        'intake' { if ($line['source'] -and $line['outcome'] -eq 'blocked') { $bySource[$line['source']].Blocked[$line['key']] = 1 } }
        'poll' { if ($line['request'] -eq 'refused' -or $line['answer'] -eq 'unreadable') { $bySource[$line['source']].Refused++ } }
        'download' {
            if (-not $downloads.ContainsKey($line['key']) -or $downloads[$line['key']]['outcome'] -ne 'saved') {
                $downloads[$line['key']] = $line
            }
        }
    }
}
$failed = New-CaseSensitiveTable
$saved = New-CaseSensitiveTable
$usable = New-CaseSensitiveTable
$unclearLinks = 0
foreach ($key in $downloads.Keys) {
    if ($spellings[$key].Count -gt 1) { $unclearLinks++; continue }
    if (-not $offers.ContainsKey($key)) { continue }
    $line = $downloads[$key]
    foreach ($offer in $offers[$key]) {
        if ($offer['order'] -ge $line['order']) { continue }
        if ($line['outcome'] -eq 'failed') { Add-ToSet $failed $offer['source'] $key }
        if ($line['outcome'] -ne 'saved') { continue }
        Add-ToSet $saved $offer['source'] $line['archive_key']
        if ($lastText[$line['archive_key']] -eq 'usable') { Add-ToSet $usable $offer['source'] $line['archive_key'] }
    }
}
if ($unclearLinks) { $notes.Add("$unclearLinks downloaded links have addresses that differ only in case, so nobody gets credit.") }
if ($record.Damaged) { $notes.Add("$($record.Damaged) lines in the record are damaged.") }

function Get-SetCount([hashtable]$Table, [string]$Key) { if ($Table.ContainsKey($Key)) { $Table[$Key].Count } else { 0 } }
$sources = foreach ($id in $sourceIds) {
    $entry = $classFile['sources'][$id]
    [pscustomobject]@{
        Source = $id
        Class = $class[$id]
        Replaces = if ($entry) { $entry['replaces'] } else { $null }
        Offered = $bySource[$id].Offered.Count
        Trial = Get-SetCount $trialOffers $id
        HeldBack = @($bySource[$id].Offered.Values | Where-Object { $_ -eq 'held_back' }).Count
        Blocked = $bySource[$id].Blocked.Count
        Failed = Get-SetCount $failed $id
        Saved = Get-SetCount $saved $id
        Usable = Get-SetCount $usable $id
        InArchive = Get-SetCount $inArchive $id
        OnlyAdded = Get-SetCount $added $id
        FailedPolls = $bySource[$id].Refused
    }
}

# --- Searches ----------------------------------------------------------------------------------

$searches = @($lines | Where-Object { $_['line'] -eq 'poll' -and $_['kind'] -eq 'brave' -and $_['request'] -eq 'accepted' })
$searchMonths = foreach ($month in $record.Months | Sort-Object) {
    if ($month -lt $fromDay.Substring(0, 7) -or $month -gt $toDay.Substring(0, 7)) { continue }
    $all = @($searches | Where-Object { $_['month'] -eq $month })
    $inPeriod = @($all | Where-Object { Test-InPeriod $_ })
    [pscustomobject]@{
        Month = $month
        Accepted = $inPeriod.Count
        Readable = @($inPeriod | Where-Object { $_['answer'] -eq 'read' }).Count
        MonthTotal = $all.Count
    }
}

$report = [pscustomobject]@{
    From = $fromDay
    To = $toDay
    Sources = @($sources)
    Days = @($days.Values | ForEach-Object {
            $day = $_
            $known = $day.Status -ne 'unknown'
            $row = [ordered]@{ Day = $day.Day; Status = $day.Status }
            foreach ($measure in $measures) {
                $row[$measure] = if ($known) { [long]($day[$measure].Values | Measure-Object -Sum).Sum } else { $null }
            }
            foreach ($group in $groups) {
                $row["Documents_$group"] = if ($known) { $day.Documents[$group] } else { $null }
            }
            [pscustomobject]$row
        })
    CompleteDays = @($days.Values | Where-Object { $_.Status -eq 'complete' }).Count
    CountedDays = $counted.Count
    Growth = Get-Growth $counted
    GrowthLastSeven = Get-Growth $lastSeven
    Searches = @($searchMonths)
    Notes = @($notes | Select-Object -Unique)
}
if ($PassThru) { return $report }

"News sources, $fromDay to $toDay (Swedish days)"
"Complete days: $($report.CompleteDays) of $($days.Count). Averages use $($report.CountedDays) days; unknown days are left out."
$report.Sources | Format-Table Source, Class, Offered, Trial, HeldBack, Blocked, Failed, Saved, Usable, InArchive, OnlyAdded, FailedPolls -AutoSize | Out-String -Width 220
'OnlyAdded: in an archive, and no unchanged source had offered it.'
$report.Days | Select-Object Day, Status,
@{ n = 'Saved'; e = { $_.Saved ?? 'unknown' } },
@{ n = 'Documents'; e = { $_.Documents ?? 'unknown' } },
@{ n = 'Words'; e = { $_.Words ?? 'unknown' } },
@{ n = 'Characters'; e = { $_.Characters ?? 'unknown' } },
@{ n = 'Unchanged'; e = { $_.Documents_unchanged } },
@{ n = 'OnlyAdded'; e = { $_.Documents_only_added } },
@{ n = 'HeldBack'; e = { $_.Documents_held_back_by_unchanged } },
@{ n = 'Unclear'; e = { $_.Documents_unclear } } | Format-Table -AutoSize | Out-String -Width 220
'Growth on top of the unchanged sources (limit: a third). Lowest counts proven additions, highest everything uncertain.'
foreach ($measure in $measures) {
    foreach ($span in @('whole period', $report.Growth), @("last $($lastSeven.Count) counted days", $report.GrowthLastSeven)) {
        $value = $span[1].$measure
        "  {0,-10} {1,-22} {2,9} a day, growth {3} to {4} %" -f $measure, $span[0], ($value.PerDay ?? 'unknown'), ($value.LowPercent ?? 'unknown'), ($value.HighPercent ?? 'unknown')
    }
}
''
$report.Searches | Format-Table Month, Accepted, Readable, MonthTotal -AutoSize | Out-String -Width 120
if ($report.Notes) { 'Notes:'; $report.Notes | ForEach-Object { "  $_" } }
