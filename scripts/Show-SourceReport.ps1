#Requires -Version 7.0
<#
.SYNOPSIS
Shows what each news source contributed, and how much the morning archive grew.

.DESCRIPTION
Reads the private source record (.source_log-*.jsonl) and the kept morning archives
(.archive_history\) in an output folder. It only reads.

Days are calendar days in Swedish time. Desktop sessions, plain batches and morning runs
can all cover a day when they finish with a readable source list. If any non-trial searches
were enabled, at least one needs a readable answer or a skip backed by such an answer less
than 20 hours earlier. Days with missing or damaged records are shown as unknown.

Saved growth uses covered days. Archive growth needs at least two distinct window starts and
seven Swedish calendar days across complete windows with stable non-trial sources. The latest
eligible end supersedes earlier windows with the same start. Window figures exclude articles
already in a kept archive ending at or before that window's start. For growth, each article is
credited once at the publishing run of the earliest chosen window that counts it.
Day and source figures count an article in the first archive that contains it. A missing copy
leaves the day's saved figures available and its archive figures unknown.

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

function Read-Instant([string]$Value) {
    $instant = [datetimeoffset]::MinValue
    if ($Value -match '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$' -and
        [datetimeoffset]::TryParse($Value, $invariant, 'None', [ref]$instant)) {
        $instant.UtcDateTime
    }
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
                $line = ConvertFrom-Json -InputObject $text -AsHashtable -DateKind String
                $at = Read-Instant $line['at']
                if (-not $at -or -not $line['line'] -or -not $line['run']) { throw 'incomplete line' }
                if (($line['line'] -in 'link', 'intake', 'download' -and (-not $line['key'] -or -not $line['url'])) -or
                    ($line['line'] -in 'poll', 'link' -and -not $line['source']) -or
                    (($line['line'] -eq 'text' -or ($line['line'] -eq 'download' -and $line['outcome'] -eq 'saved')) -and
                        -not $line['archive_key'])) { throw 'incomplete article or source line' }
            } catch {
                # Its own day is unreadable, so the days on both sides are in doubt.
                $damaged++
                [void]$damagedDays.Add($lastDay)
                $afterDamage = $true
                continue
            }
            $line['day'] = Get-SwedishDay $at
            $line['instant'] = $at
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
    $fetched = $null
    $inHeader = $false
    $stated = $null
    $inIndex = $false
    $damaged = $false
    try {
        $content = [IO.File]::ReadAllText($File.FullName)
    } catch {
        $content = ''
        $damaged = $true
    }
    foreach ($line in ($content -split '\r?\n')) {
        if ($line -ceq '===== DOC START =====') {
            if ($null -ne $block) { $damaged = $true }
            $block = [Text.StringBuilder]::new()
            $url = $null
            $fetched = $null
            $inHeader = $true
        } elseif ($line -ceq '===== DOC END =====' -and $null -ne $block) {
            if (-not $url) { $damaged = $true }
            $text = $block.ToString()
            $documents.Add(@{
                    Key = Get-ArticleKey $url
                    Fetched = $fetched
                    Words = [regex]::Matches($text, '\S+').Count
                    Characters = $text.Length - [regex]::Matches($text, '[\uDC00-\uDFFF]').Count
                })
            $block = $null
        } elseif ($null -ne $block) {
            if ($line -eq '') { $inHeader = $false }
            if ($inHeader -and $line.StartsWith('url: ')) { $url = $line.Substring(5) }
            if ($inHeader -and $line.StartsWith('fetched_utc: ')) { $fetched = Read-Instant $line.Substring(13) }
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
        Complete = -not $damaged -and $null -ne $end -and $null -ne $stated -and
            $stated -eq $documents.Count -and -not $inIndex -and $null -eq $block
    }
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
$runsByDay = @{}
$searchPolls = [Collections.Generic.List[object]]::new()
$firstRecordedDay = $null
$lastRecordedDay = $null
foreach ($line in $lines) {
    $day = $line['day']
    if (-not $firstRecordedDay -or $day -lt $firstRecordedDay) { $firstRecordedDay = $day }
    if (-not $lastRecordedDay -or $day -gt $lastRecordedDay) { $lastRecordedDay = $day }
    if ($line['line'] -eq 'run_start') {
        $run = @{
            Start = $line; End = $null
            SourceSet = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            Searches = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            Satisfied = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
        }
        $runs[$line['run']] = $run
        if (-not $runsByDay.ContainsKey($day)) { $runsByDay[$day] = [Collections.Generic.List[object]]::new() }
        $runsByDay[$day].Add($run)
        $inBaseline = $baseline -and $day -ge $baseline['from'] -and $day -le $baseline['to']
        foreach ($source in @($line['sources'])) {
            if (-not $source) { continue }
            if (Test-InPeriod $line) { Add-ToSet $settings $source['id'] $source['fingerprint'] }
            if ($inBaseline) { Add-ToSet $baselineSettings $source['id'] $source['fingerprint'] }
            if ($source['trial'] -eq $true) { continue }
            [void]$run.SourceSet.Add($source['id'] + "`0" + $source['fingerprint'])
            if ($source['kind'] -eq 'Brave') { [void]$run.Searches.Add($source['id']) }
        }
    } elseif ($line['line'] -eq 'run_end' -and $runs.Contains($line['run'])) {
        $runs[$line['run']].End = $line
    } elseif ($line['line'] -eq 'poll' -and $line['request'] -in 'accepted', 'skipped') {
        $searchPolls.Add($line)
    }
}

$lastRead = New-CaseSensitiveTable
# When timestamps tie, a read at the same instant is not an earlier read.
foreach ($poll in ($searchPolls | Sort-Object { $_['instant'] }, { $_['request'] -ne 'skipped' })) {
    $id = $poll['source']
    $at = $poll['instant']
    $read = $poll['request'] -eq 'accepted' -and $poll['answer'] -eq 'read'
    if ($read) { $lastRead[$id] = $at }
    if ($read -or ($poll['request'] -eq 'skipped' -and $lastRead.ContainsKey($id) -and
            ($at - $lastRead[$id]).TotalHours -lt 20)) {
        $run = $runs[$poll['run']]
        if ($run -and $run.Searches.Contains($id)) { [void]$run.Satisfied.Add($id) }
    }
}

$covered = [Collections.Generic.HashSet[string]]::new()
$unended = [Collections.Generic.HashSet[string]]::new()
foreach ($run in $runs.Values) {
    $start = $run.Start
    $day = $start['day']
    if (-not $run.End) { [void]$unended.Add($day); continue }
    $finished = if ($start['kind'] -eq 'morning') { $run.End['status'] -in 'exported', 'nothing_new' }
    else { $run.End['outcome'] -eq 'finished' }
    if (-not $finished -or $null -eq $start['sources'] -or ($run.Searches.Count -and -not $run.Satisfied.Count)) { continue }
    [void]$covered.Add($day)
    if (-not (Test-InPeriod $start)) { continue }
    foreach ($id in $run.Searches) {
        if (-not $run.Satisfied.Contains($id)) { $notes.Add("$day Search $id was not satisfied (run $($start['run'])).") }
    }
}

function Get-DayStatus([string]$Day) {
    if (-not $firstRecordedDay -or $Day -lt $firstRecordedDay -or $Day -gt $lastRecordedDay -or
        $record.DamagedDays.Contains($Day)) { return 'unknown' }
    # A run just after Swedish midnight can still be in the previous UTC month's file.
    $hasRuns = $runsByDay.ContainsKey($Day)
    if (-not $hasRuns -and -not $record.Months.Contains($Day.Substring(0, 7))) { return 'unknown' }
    if ($covered.Contains($Day)) { return 'covered' }
    if ($unended.Contains($Day)) { return 'unknown' }
    if ($hasRuns) { return 'not_covered' }
    'no_run'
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

# --- Days and archives -------------------------------------------------------------------------

$measures = 'Saved', 'Documents', 'Words', 'Characters'
$archiveMeasures = 'Documents', 'Words', 'Characters'
$groups = 'unchanged', 'only_added', 'held_back_by_unchanged', 'unclear'

function New-Counts([string[]]$Measures) {
    $counts = @{}
    foreach ($measure in $Measures) {
        $counts[$measure] = @{}
        foreach ($group in $groups) { $counts[$measure][$group] = 0L }
    }
    $counts
}

$days = [ordered]@{}
for ($date = $From.Date; $date -le $To.Date; $date = $date.AddDays(1)) {
    $day = $date.ToString('yyyy-MM-dd', $invariant)
    $entry = New-Counts $measures
    $entry.Day = $day
    $entry.Status = Get-DayStatus $day
    $entry.ArchiveKnown = $entry.Status -ne 'unknown'
    $days[$day] = $entry
}

$savedOutsideCoverage = 0
foreach ($key in $firstSaved.Keys) {
    $line = $firstSaved[$key]
    if ($days.Contains($line['day'])) {
        $day = $days[$line['day']]
        $day.Saved[(Get-Credit $key $line['order']).Group]++
        if ($day.Status -ne 'covered') { $savedOutsideCoverage++ }
    }
}
if ($savedOutsideCoverage) {
    $notes.Add("Saved articles left out of growth because their days were not covered: $savedOutsideCoverage.")
}

$historyFolder = Join-Path $OutputDirectory '.archive_history'
$archives = @(if (Test-Path -LiteralPath $historyFolder) {
        Get-ChildItem -LiteralPath $historyFolder -Filter '*.md' -File -Force | ForEach-Object { Read-Archive $_ }
    })
$archives = @($archives | Sort-Object { $_.End }, { $_.Number })
$copies = @{}
foreach ($archive in $archives) {
    if ($archive.End) { $copies["$($archive.End)/$($archive.Number)"] = $archive }
    else { $notes.Add("$($archive.Name) in the archive history has no window end in its name and is left out.") }
}

function Get-Window($Run, $Copy, $Since, $Until) {
    $window = @{
        Copy = $Copy; Order = $Run.End['order']; Superseded = $false
    }
    $window.Archive = if ($Copy) { $Copy.Name } else { $null }
    $window.Start = $Since
    $window.End = $Until
    $window.Days = $null
    $window.Mixed = $false
    $window.CopyComplete = $Copy -and $Copy.Complete
    $window.Day = $Run.Start['day']
    $reasons = [Collections.Generic.List[string]]::new()
    if (-not $Copy) { $reasons.Add('Missing kept copy') }
    elseif (-not $Copy.Complete) { $reasons.Add('Incomplete kept copy') }
    if (-not $Since) { $reasons.Add('Unknown window start') }
    if (-not $Until) { $reasons.Add('Unknown window end') }
    if ($Since -and $Until) {
        if ($Since -gt $Until) {
            $reasons.Add('Window start is after its end')
        } else {
            $startDay = [datetime]::ParseExact((Get-SwedishDay $Since), 'yyyy-MM-dd', $invariant)
            $endDay = [datetime]::ParseExact((Get-SwedishDay $Until), 'yyyy-MM-dd', $invariant)
            $window.StartDay = $startDay
            $window.EndDay = $endDay
            $window.Days = ($endDay - $startDay).Days
            $sourceSet = $null
            $unknownDays = [Collections.Generic.List[string]]::new()
            $unreadableRuns = 0
            for ($date = $startDay; $date -le $endDay; $date = $date.AddDays(1)) {
                $day = $date.ToString('yyyy-MM-dd', $invariant)
                if ((Get-DayStatus $day) -eq 'unknown') { $unknownDays.Add($day) }
                foreach ($entry in $runsByDay[$day]) {
                    $at = $entry.Start['instant']
                    if ($at -le $Since -or $at -gt $Until) { continue }
                    if ($null -eq $entry.Start['sources']) { $unreadableRuns++; continue }
                    if ($null -eq $sourceSet) { $sourceSet = $entry.SourceSet }
                    elseif (-not $sourceSet.SetEquals($entry.SourceSet)) { $window.Mixed = $true }
                }
            }
            if ($unknownDays.Count) { $reasons.Add("Unknown days ($($unknownDays -join ', '))") }
            if ($unreadableRuns) { $reasons.Add("$unreadableRuns runs with unreadable source lists") }
            if ($Copy) {
                $missing = 0
                foreach ($document in $Copy.Documents) {
                    if ($document.Fetched -and ($document.Fetched -lt $Since -or $document.Fetched -ge $Until)) { continue }
                    if (-not $firstSaved.ContainsKey($document.Key)) { $missing++ }
                }
                if ($missing) { $reasons.Add("$missing articles without a saved download") }
            }
        }
    }
    $window.Complete = $reasons.Count -eq 0
    $window.Reason = $reasons -join '. '
    $window
}

$windows = [Collections.Generic.List[object]]::new()
$publishers = @{} # copy name -> publishing run
$published = $runs.Values | Where-Object { $_.Start['kind'] -eq 'morning' -and $_.End -and $_.End['status'] -eq 'exported' } |
    Sort-Object { $_.End['order'] }
$copyNumbers = @{}
foreach ($run in $published) {
    $until = Read-Instant $run.End['until_utc']
    $since = Read-Instant $run.End['since_utc']
    $copy = $null
    if ($until) {
        $end = $until.ToString('yyyyMMdd\THHmmss.fff\Z', $invariant)
        $copyNumbers[$end] = 1 + $copyNumbers[$end]
        $copy = $copies["$end/$($copyNumbers[$end])"]
    }
    if (Test-InPeriod $run.Start) {
        $window = Get-Window $run $copy $since $until
        $windows.Add($window)
        if (-not $window.CopyComplete) { $days[$window.Day].ArchiveKnown = $false }
    }
    if ($copy) { $publishers[$copy.Name] = $run }
}

$added = New-CaseSensitiveTable # source -> archived articles no unchanged source had offered
$inArchive = New-CaseSensitiveTable
$firstArchiveEnd = New-CaseSensitiveTable # article key -> earliest end across all kept copies
foreach ($archive in $archives) {
    if (-not $archive.End) { continue }
    $end = [datetime]::ParseExact($archive.End, 'yyyyMMdd\THHmmss.fff\Z', $invariant, 'AssumeUniversal, AdjustToUniversal')
    $publisher = $publishers[$archive.Name]
    if ($publisher) {
        $day = $publisher.Start['day']
        $order = $publisher.End['order']
    } else {
        $day = Get-SwedishDay $end
        $order = [int]::MaxValue
        if ($days.Contains($day)) {
            $days[$day].ArchiveKnown = $false
            $notes.Add("$($archive.Name) belongs to no recorded run.")
        }
    }
    foreach ($document in $archive.Documents) {
        $key = $document.Key
        if ($firstArchiveEnd.ContainsKey($key)) { continue }
        $firstArchiveEnd[$key] = $end
        if (-not $days.Contains($day)) { continue }
        $credit = Get-Credit $key $order
        $entry = $days[$day]
        $entry.Documents[$credit.Group]++
        $entry.Words[$credit.Group] += $document.Words
        $entry.Characters[$credit.Group] += $document.Characters
        foreach ($source in $credit.Sources) {
            Add-ToSet $inArchive $source $key
            if ($credit.Group -eq 'only_added') { Add-ToSet $added $source $key }
        }
    }
}

# --- Growth: what new and repaired sources add on top of the unchanged ones --------------------

function Get-ArchiveCounts([object[]]$Windows) {
    $counts = New-Counts $archiveMeasures
    $counted = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($window in $Windows) {
        foreach ($document in $window.Copy.Documents) {
            $key = $document.Key
            if ($window.Start -and $firstArchiveEnd[$key] -le $window.Start) { continue }
            if (-not $counted.Add($key)) { continue }
            $group = (Get-Credit $key $window.Order).Group
            $counts.Documents[$group]++
            $counts.Words[$group] += $document.Words
            $counts.Characters[$group] += $document.Characters
        }
    }
    $counts
}

function Get-GrowthMeasure([object[]]$Rows, [string]$Measure, [int]$Span) {
    $sum = @{}
    foreach ($group in $groups) {
        $sum[$group] = ($Rows | ForEach-Object { $_[$Measure][$group] } | Measure-Object -Sum).Sum ?? 0
    }
    $possible = $sum['only_added'] + $sum['held_back_by_unchanged'] + $sum['unclear']
    $total = $possible + $sum['unchanged']
    [pscustomobject]@{
        PerDay = if ($Span) { [math]::Round($total / $Span, 1) } else { $null }
        # The lowest value counts only proven additions, the highest everything not proven unchanged.
        LowPercent = if ($sum['unchanged']) { [math]::Round(100 * $sum['only_added'] / $sum['unchanged'], 1) } else { $null }
        HighPercent = if ($sum['unchanged']) { [math]::Round(100 * $possible / $sum['unchanged'], 1) } else { $null }
    }
}

function Get-Growth([object[]]$CoveredDays, [object[]]$EligibleWindows, [switch]$LastSeven) {
    $chosen = [Collections.Generic.List[object]]::new()
    $span = [Collections.Generic.HashSet[datetime]]::new()
    foreach ($window in $EligibleWindows) {
        $chosen.Add($window)
        for ($date = $window.StartDay; $date -lt $window.EndDay; $date = $date.AddDays(1)) {
            [void]$span.Add($date)
        }
        if ($LastSeven -and $span.Count -ge 7 -and $chosen.Count -ge 2) { break }
    }
    $growth = [ordered]@{
        SavedDays = @($CoveredDays | ForEach-Object { $_.Day })
        ArchiveWindows = @($chosen | ForEach-Object { $_.Archive })
        ArchiveDays = $span.Count
        Saved = Get-GrowthMeasure $CoveredDays 'Saved' $CoveredDays.Count
    }
    $archiveCounts = if ($span.Count -ge 7 -and $chosen.Count -ge 2) {
        Get-ArchiveCounts @($chosen | Sort-Object { $_.Order })
    }
    foreach ($measure in $archiveMeasures) {
        $growth[$measure] = if ($archiveCounts) { Get-GrowthMeasure @($archiveCounts) $measure $span.Count } else { $null }
    }
    [pscustomobject]$growth
}

$coveredDays = @($days.Values | Where-Object { $_.Status -eq 'covered' })
$lastSeven = @($coveredDays | Select-Object -Last 7)
$completeWindows = @($windows | Where-Object { $_.Complete })
$eligibleStarts = [Collections.Generic.HashSet[datetime]]::new()
$eligibleWindows = @(foreach ($window in ($completeWindows | Where-Object { -not $_.Mixed } | Sort-Object { $_.End } -Descending -Stable)) {
        if ($eligibleStarts.Add($window.Start)) { $window }
        else { $window.Superseded = $true }
    })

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
            $row = [ordered]@{ Day = $day.Day; Status = $day.Status }
            foreach ($measure in $measures) {
                $known = if ($measure -eq 'Saved') { $day.Status -ne 'unknown' } else { $day.ArchiveKnown }
                $row[$measure] = if ($known) { [long]($day[$measure].Values | Measure-Object -Sum).Sum } else { $null }
            }
            foreach ($group in $groups) {
                $row["Documents_$group"] = if ($day.ArchiveKnown) { $day.Documents[$group] } else { $null }
            }
            [pscustomobject]$row
        })
    CoveredDays = $coveredDays.Count
    CountedDays = @($days.Values | Where-Object { $_.Status -ne 'unknown' }).Count
    Windows = @($windows | ForEach-Object {
            $window = $_
            $row = [ordered]@{
                Archive = $window.Archive; Day = $window.Day; Start = $window.Start; End = $window.End
                Days = $window.Days; Complete = $window.Complete; Mixed = $window.Mixed
                Superseded = $window.Superseded; Reason = $window.Reason
            }
            $counts = if ($window.CopyComplete) { Get-ArchiveCounts @($window) }
            foreach ($measure in 'Documents', 'Words') {
                $row[$measure] = if ($counts) { [long]($counts[$measure].Values | Measure-Object -Sum).Sum } else { $null }
                foreach ($group in $groups) {
                    $row["${measure}_$group"] = if ($counts) { $counts[$measure][$group] } else { $null }
                }
            }
            [pscustomobject]$row
        })
    CompleteWindows = @($completeWindows | ForEach-Object { $_.Start } | Sort-Object -Unique).Count
    Growth = Get-Growth $coveredDays $eligibleWindows
    GrowthLastSeven = Get-Growth $lastSeven $eligibleWindows -LastSeven
    Searches = @($searchMonths)
    Notes = @($notes | Select-Object -Unique)
}
if ($PassThru) { return $report }

"News sources, $fromDay to $toDay (Swedish days)"
"Covered days: $($report.CoveredDays) of $($days.Count). Complete archive windows with distinct starts: $($report.CompleteWindows)."
$report.Sources | Format-Table Source, Class, Offered, Trial, HeldBack, Blocked, Failed, Saved, Usable, InArchive, OnlyAdded, FailedPolls -AutoSize | Out-String -Width 220
'OnlyAdded: in an archive, and no unchanged source had offered it.'
$report.Days | Select-Object Day, Status,
@{ n = 'Saved'; e = { $_.Saved ?? 'unknown' } },
@{ n = 'Documents'; e = { $_.Documents ?? 'unknown' } },
@{ n = 'Words'; e = { $_.Words ?? 'unknown' } },
@{ n = 'Characters'; e = { $_.Characters ?? 'unknown' } },
@{ n = 'Unchanged'; e = { $_.Documents_unchanged ?? 'unknown' } },
@{ n = 'OnlyAdded'; e = { $_.Documents_only_added ?? 'unknown' } },
@{ n = 'HeldBack'; e = { $_.Documents_held_back_by_unchanged ?? 'unknown' } },
@{ n = 'Unclear'; e = { $_.Documents_unclear ?? 'unknown' } } | Format-Table -AutoSize | Out-String -Width 220
if ($report.Windows.Count) {
    'Archive windows (UTC bounds, Swedish calendar days)'
    $report.Windows | Select-Object Day,
    @{ n = 'Archive'; e = { $_.Archive ?? 'missing' } },
    @{ n = 'Start'; e = { if ($_.Start) { $_.Start.ToString('u', $invariant) } else { 'unknown' } } },
    @{ n = 'End'; e = { if ($_.End) { $_.End.ToString('u', $invariant) } else { 'unknown' } } },
    Days, Complete, Mixed,
    @{ n = 'Documents'; e = { $_.Documents ?? 'unknown' } },
    @{ n = 'Words'; e = { $_.Words ?? 'unknown' } },
    @{ n = 'Reason'; e = { if ($_.Superseded) { 'Superseded' } else { $_.Reason } } } |
        Format-Table -AutoSize -Wrap | Out-String -Width 220
}
'Growth on top of the unchanged sources (limit: a third). Lowest counts proven additions, highest everything uncertain.'
foreach ($period in @('whole period', $report.Growth), @('recent', $report.GrowthLastSeven)) {
    $growth = $period[1]
    "$($period[0]): $($growth.SavedDays.Count) covered days $($growth.SavedDays -join ', ')"
    if ($growth.ArchiveWindows.Count) {
        "  Archive windows ($($growth.ArchiveDays) spanned days): $($growth.ArchiveWindows -join ', ')"
    }
    foreach ($measure in $measures) {
        $value = $growth.$measure
        if ($measure -eq 'Saved' -and -not $growth.SavedDays.Count) {
            '  Saved: no covered days'
        } elseif ($null -eq $value) {
            "  ${measure}: not enough archives"
        } else {
            "  {0,-10} {1,9} a day, growth {2} to {3} %" -f $measure, $value.PerDay, ($value.LowPercent ?? 'unknown'), ($value.HighPercent ?? 'unknown')
        }
    }
}
''
$report.Searches | Format-Table Month, Accepted, Readable, MonthTotal -AutoSize | Out-String -Width 120
if ($report.Notes) { 'Notes:'; $report.Notes | ForEach-Object { "  $_" } }
