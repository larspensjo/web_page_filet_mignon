#Requires -Version 7.0
Set-StrictMode -Version Latest

BeforeAll {
    $script:reportScript = Join-Path $PSScriptRoot '..\Show-SourceReport.ps1'

    function New-Output {
        $folder = Join-Path $TestDrive ([guid]::NewGuid())
        New-Item -ItemType Directory -Path (Join-Path $folder '.archive_history') -Force | Out-Null
        $folder
    }

    # Lines are written in order, at 06:00 UTC on their day unless a time is given.
    function Add-Line([string]$Folder, [string]$Day, [string]$Run, [string]$Kind, [hashtable]$Fields = @{}) {
        $line = @{
            at = "${Day}T06:00:00.000Z"; run = $Run; line = $Kind; source = $null; key = $null; url = $null
        }
        foreach ($name in $Fields.Keys) { $line[$name] = $Fields[$name] }
        $file = Join-Path $Folder ".source_log-$($line.at.Substring(0, 7)).jsonl"
        [IO.File]::AppendAllText($file, ($line | ConvertTo-Json -Depth 5 -Compress) + "`n")
    }

    function Add-Start([string]$Folder, [string]$Day, [string]$Run, [string]$Kind = 'morning',
        [hashtable]$Settings = @{ old = 'f1'; new = 'f2' }, [string]$At = "${Day}T06:00:00Z") {
        $sources = @($Settings.Keys | ForEach-Object { @{ id = $_; kind = 'Rss'; trial = $false; fingerprint = $Settings[$_] } })
        Add-Line $Folder $Day $Run 'run_start' @{ kind = $Kind; sources = $sources; at = $At }
    }

    function Add-Offer([string]$Folder, [string]$Day, [string]$Run, [string]$Source, [string]$Url, [string]$Outcome = 'passed_on') {
        Add-Line $Folder $Day $Run 'link' @{ source = $Source; url = $Url; key = $Url.ToLowerInvariant(); outcome = $Outcome }
    }

    function Add-Download([string]$Folder, [string]$Day, [string]$Run, [string]$Url, [string]$Outcome = 'saved', [string]$Final = $Url) {
        Add-Line $Folder $Day $Run 'download' @{ url = $Url; key = $Url.ToLowerInvariant(); archive_key = $Final; outcome = $Outcome }
        if ($Outcome -eq 'saved') {
            Add-Line $Folder $Day $Run 'text' @{ url = $Final; key = $Final.ToLowerInvariant(); archive_key = $Final; outcome = 'usable' }
        }
    }

    function Add-End([string]$Folder, [string]$Day, [string]$Run, [string]$Status = 'nothing_new',
        [string]$Since = '', [string]$Until = "${Day}T06:00:00Z") {
        Add-Line $Folder $Day $Run 'run_end' @{
            outcome = 'finished'; status = $Status
            since_utc = if ($Since) { $Since } else { $null }
            until_utc = if ($Status -eq 'exported') { $Until } else { $null }
        }
    }

    function Add-Archive([string]$Folder, [string]$Day, [string[]]$Urls, [string]$Body = 'one two three',
        [string]$Suffix = '', [string]$Fetched = '', [string]$Time = '060000') {
        $text = ''
        foreach ($url in $Urls) {
            $dateHeader = if ($Fetched) { "fetched_utc: $Fetched`n" } else { '' }
            $text += "===== DOC START =====`nurl: $url`n${dateHeader}tokens: 9000`n`n$Body`n===== DOC END =====`n`n"
        }
        $text += "===== ARCHIVE INDEX =====`nexport_schema: 2`ndoc_count: $($Urls.Count)`n===== INDEX END =====`n"
        $name = "archive-$($Day.Replace('-', ''))T$Time.000Z$Suffix.md"
        [IO.File]::WriteAllText((Join-Path $Folder ".archive_history\$name"), $text)
    }

    function Add-Morning([string]$Folder, [string]$Day, [string]$Run, [string[]]$Urls, [string]$Source = 'old', [string]$Since = '') {
        Add-Start $Folder $Day $Run
        foreach ($url in $Urls) {
            Add-Offer $Folder $Day $Run $Source $url
            Add-Download $Folder $Day $Run $url
        }
        Add-End $Folder $Day $Run 'exported' -Since $Since
        Add-Archive $Folder $Day $Urls
    }

    function Add-Session([string]$Folder, [string]$Day, [string]$Run, [string]$Kind = 'desktop', [string]$Outcome = 'finished') {
        Add-Start $Folder $Day $Run $Kind
        Add-Line $Folder $Day $Run 'run_end' @{ outcome = $Outcome }
    }

    function Add-SearchStart([string]$Folder, [string]$Day, [string]$Run, [string[]]$Ids, [string]$Rss) {
        $sources = @($Ids | ForEach-Object { @{ id = $_; kind = 'Brave'; trial = $false; fingerprint = "settings-$_" } })
        if ($Rss) { $sources += @{ id = $Rss; kind = 'Rss'; trial = $false; fingerprint = "settings-$Rss" } }
        Add-Line $Folder $Day $Run 'run_start' @{ kind = 'desktop'; sources = $sources }
    }

    function Get-Report([string]$Folder, [string]$From, [string]$To = $From, [hashtable]$Classes = $null) {
        $Classes ??= @{ sources = @{ old = @{ class = 'unchanged' }; new = @{ class = 'new' } } }
        $file = Join-Path $Folder 'classes.json'
        $Classes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $file
        & $script:reportScript -OutputDirectory $Folder -From $From -To $To -Classes $file -PassThru
    }

    function Get-Source($Report, [string]$Id) { $Report.Sources | Where-Object Source -EQ $Id }
}

Describe 'Show-SourceReport' {
    It 'counts every outcome for the source that offered the link' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        foreach ($name in 'saved', 'failed', 'blocked') { Add-Offer $folder '2027-01-11' 'r1' 'new' "https://example.com/$name" }
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://example.com/held' 'held_back'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://example.com/trial' 'trial'
        Add-Line $folder '2027-01-11' 'r1' 'intake' @{ source = 'new'; url = 'https://example.com/blocked'; key = 'https://example.com/blocked'; outcome = 'blocked' }
        Add-Download $folder '2027-01-11' 'r1' 'https://example.com/saved'
        Add-Download $folder '2027-01-11' 'r1' 'https://example.com/failed' 'failed'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://example.com/saved'

        $new = Get-Source (Get-Report $folder '2027-01-11') 'new'

        $new.Offered | Should -Be 4
        $new.Trial | Should -Be 1
        $new.HeldBack | Should -Be 1
        $new.Blocked | Should -Be 1
        $new.Failed | Should -Be 1
        $new.Saved | Should -Be 1
        $new.Usable | Should -Be 1
        $new.InArchive | Should -Be 1
        $new.OnlyAdded | Should -Be 1
    }

    It 'gives a new source no sole credit when an unchanged one offered the link as <Outcome>' -ForEach @(
        @{ Outcome = 'passed_on'; Group = 'unchanged' }
        @{ Outcome = 'repeat'; Group = 'unchanged' }
        @{ Outcome = 'held_back'; Group = 'held_back_by_unchanged' }
    ) {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://example.com/a'
        Add-Offer $folder '2027-01-11' 'r1' 'old' 'https://example.com/a' $Outcome
        Add-Download $folder '2027-01-11' 'r1' 'https://example.com/a'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://example.com/a'

        $report = Get-Report $folder '2027-01-11'

        (Get-Source $report 'new').InArchive | Should -Be 1
        (Get-Source $report 'old').InArchive | Should -Be 1
        (Get-Source $report 'new').OnlyAdded | Should -Be 0
        $report.Days[0]."Documents_$Group" | Should -Be 1
    }

    It 'credits a download held over to the next run to the source of the first run' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://example.com/late'
        Add-Download $folder '2027-01-11' 'r1' 'https://example.com/late' 'deferred'
        Add-End $folder '2027-01-11' 'r1'
        Add-Start $folder '2027-01-12' 'r2'
        Add-Download $folder '2027-01-12' 'r2' 'https://example.com/late'
        Add-End $folder '2027-01-12' 'r2' 'exported'
        Add-Archive $folder '2027-01-12' 'https://example.com/late'

        $new = Get-Source (Get-Report $folder '2027-01-12') 'new'

        $new.Offered | Should -Be 0
        $new.Saved | Should -Be 1
        $new.OnlyAdded | Should -Be 1
    }

    It 'follows a redirect to the archived article' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://short.example.com/1'
        Add-Download $folder '2027-01-11' 'r1' 'https://short.example.com/1' 'saved' 'https://example.com/Story'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://example.com/Story'

        (Get-Source (Get-Report $folder '2027-01-11') 'new').OnlyAdded | Should -Be 1
    }

    It 'gives nobody credit when two addresses differ only in case' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://example.com/AbC'
        Add-Offer $folder '2027-01-11' 'r1' 'old' 'https://example.com/aBc'
        Add-Download $folder '2027-01-11' 'r1' 'https://example.com/AbC'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://example.com/AbC'

        $report = Get-Report $folder '2027-01-11'

        (Get-Source $report 'new').Saved | Should -Be 0
        (Get-Source $report 'new').InArchive | Should -Be 0
        $report.Days[0].Documents_unclear | Should -Be 1
    }

    It 'counts an article once over two runs on one day and a replayed archive' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'
        Add-Start $folder '2027-01-11' 'r2'
        Add-Offer $folder '2027-01-11' 'r2' 'new' 'https://example.com/b'
        Add-Download $folder '2027-01-11' 'r2' 'https://example.com/b'
        Add-End $folder '2027-01-11' 'r2' 'exported'
        Add-Archive $folder '2027-01-11' 'https://example.com/a', 'https://example.com/b' -Suffix '-2'

        $report = Get-Report $folder '2027-01-11'

        $report.CoveredDays | Should -Be 1
        $report.Days[0].Documents | Should -Be 2
        $report.Days[0].Documents_unchanged | Should -Be 1
        $report.Days[0].Documents_only_added | Should -Be 1
    }

    It 'does not count an article again on a later day' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'
        Add-Morning $folder '2027-01-12' 'r2' 'https://example.com/a'

        (Get-Report $folder '2027-01-12').Days[0].Documents | Should -Be 0
    }

    It 'leaves a day without a run out of saved growth' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'
        Add-Morning $folder '2027-01-13' 'r2' 'https://example.com/b', 'https://example.com/c'

        $report = Get-Report $folder '2027-01-11' '2027-01-13'

        $report.Days.Status | Should -Be 'covered', 'no_run', 'covered'
        $report.CoveredDays | Should -Be 2
        $report.CountedDays | Should -Be 3
        $report.Growth.Saved.PerDay | Should -Be 1.5
        $report.Growth.Documents | Should -BeNullOrEmpty
    }

    It 'shows unknown archive figures for <Name>' -ForEach @(
        @{ Name = 'a run without an end'; Status = 'unknown'; KnownDays = 2; Saved = $null; Reason = ''; Break = {
                param($Folder) Add-Start $Folder '2027-01-12' 'r2'
            }
        }
        @{ Name = 'a missing archive copy'; Status = 'covered'; KnownDays = 3; Saved = 0; Reason = 'Missing kept copy'; Break = {
                param($Folder)
                Add-Start $Folder '2027-01-12' 'r2'
                Add-End $Folder '2027-01-12' 'r2' 'exported' -Since '2027-01-11T06:00:00Z'
            }
        }
        @{ Name = 'a cut archive copy'; Status = 'covered'; KnownDays = 3; Saved = 1; Reason = 'Incomplete kept copy'; Break = {
                param($Folder)
                Add-Morning $Folder '2027-01-12' 'r2' 'https://example.com/b' -Since '2027-01-11T06:00:00Z'
                $copy = Join-Path $Folder '.archive_history\archive-20270112T060000.000Z.md'
                [IO.File]::WriteAllText($copy, [IO.File]::ReadAllText($copy).Substring(0, 40))
            }
        }
        @{ Name = 'a damaged line'; Status = 'unknown'; KnownDays = 2; Saved = $null; Reason = ''; Break = {
                param($Folder)
                Add-Start $Folder '2027-01-12' 'r2'
                [IO.File]::AppendAllText((Join-Path $Folder '.source_log-2027-01.jsonl'), "{`"at`":`"2027`n")
                Add-End $Folder '2027-01-12' 'r2'
            }
        }
    ) {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'
        & $Break $folder
        Add-Morning $folder '2027-01-13' 'r3' 'https://example.com/c'

        $report = Get-Report $folder '2027-01-11' '2027-01-13'

        $report.Days.Status | Should -Be 'covered', $Status, 'covered'
        if ($null -eq $Saved) { $report.Days[1].Saved | Should -BeNullOrEmpty }
        else { $report.Days[1].Saved | Should -Be $Saved }
        $report.Days[1].Documents | Should -BeNullOrEmpty
        $report.Days[1].Words | Should -BeNullOrEmpty
        $report.Days[1].Characters | Should -BeNullOrEmpty
        $report.Days[1].Documents_unchanged | Should -BeNullOrEmpty
        $report.CountedDays | Should -Be $KnownDays
        if ($Reason) {
            $window = $report.Windows | Where-Object Day -EQ '2027-01-12'
            $window.Complete | Should -BeFalse
            $window.Reason | Should -Match $Reason
        }
    }

    It 'treats days before the record began as unknown' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'

        (Get-Report $folder '2027-01-10' '2027-01-11').Days.Status | Should -Be 'unknown', 'covered'
    }

    It 'calls a source unknown when its settings differ from the baseline' {
        $folder = New-Output
        Add-Morning $folder '2027-01-04' 'r1' 'https://example.com/a'
        Add-Start $folder '2027-01-11' 'r2' 'morning' @{ old = 'changed'; new = 'f2' }
        Add-Offer $folder '2027-01-11' 'r2' 'old' 'https://example.com/b'
        Add-Download $folder '2027-01-11' 'r2' 'https://example.com/b'
        Add-End $folder '2027-01-11' 'r2' 'exported'
        Add-Archive $folder '2027-01-11' 'https://example.com/b'
        $classes = @{
            baseline = @{ from = '2027-01-04'; to = '2027-01-04' }
            sources = @{ old = @{ class = 'unchanged' }; new = @{ class = 'new' } }
        }

        $report = Get-Report $folder '2027-01-11' -Classes $classes

        (Get-Source $report 'old').Class | Should -Be 'unknown'
        (Get-Source $report 'new').Class | Should -Be 'new'
        $report.Days[0].Documents_unclear | Should -Be 1
        $report.Notes | Should -Contain 'old is listed as unchanged, but its settings changed.'
    }

    It 'measures archive size on the summary, not on the article length' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'

        $day = (Get-Report $folder '2027-01-11').Days[0]

        # url: and its value, tokens: and its value, and three words of summary.
        $day.Words | Should -Be 7
        $day.Characters | Should -Be "url: https://example.com/a`ntokens: 9000`n`none two three`n".Length
    }

    It 'gives growth as a range from proven to possible additions' {
        $folder = New-Output
        Add-Session $folder '2027-01-04' 'r0'
        Add-Morning $folder '2027-01-07' 'empty' @() -Since '2027-01-04T06:00:00Z'
        Add-Start $folder '2027-01-11' 'r1'
        $urls = foreach ($number in 1..4) { "https://example.com/old$number" }
        foreach ($url in $urls) { Add-Offer $folder '2027-01-11' 'r1' 'old' $url }
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://example.com/added'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://example.com/maybe'
        Add-Offer $folder '2027-01-11' 'r1' 'old' 'https://example.com/maybe' 'held_back'
        $urls += 'https://example.com/added', 'https://example.com/maybe'
        foreach ($url in $urls) { Add-Download $folder '2027-01-11' 'r1' $url }
        Add-End $folder '2027-01-11' 'r1' 'exported' -Since '2027-01-07T06:00:00Z'
        Add-Archive $folder '2027-01-11' $urls

        $growth = (Get-Report $folder '2027-01-07' '2027-01-11').Growth

        $growth.Documents.LowPercent | Should -Be 25
        $growth.Documents.HighPercent | Should -Be 50
        $growth.Saved.LowPercent | Should -Be 25
    }

    It 'counts accepted searches and readable answers apart, trials included' {
        $folder = New-Output
        Add-Start $folder '2027-01-10' 'r0'
        Add-Line $folder '2027-01-10' 'r0' 'poll' @{ source = 'new'; kind = 'Brave'; trial = $false; request = 'accepted'; answer = 'read' }
        Add-End $folder '2027-01-10' 'r0'
        Add-Start $folder '2027-01-11' 'r1'
        Add-Line $folder '2027-01-11' 'r1' 'poll' @{ source = 'new'; kind = 'Brave'; trial = $true; request = 'accepted'; answer = 'read' }
        Add-Line $folder '2027-01-11' 'r1' 'poll' @{ source = 'new'; kind = 'Brave'; trial = $false; request = 'accepted'; answer = 'unreadable' }
        Add-Line $folder '2027-01-11' 'r1' 'poll' @{ source = 'new'; kind = 'Brave'; trial = $false; request = 'refused' }
        Add-Line $folder '2027-01-11' 'r1' 'poll' @{ source = 'old'; kind = 'Rss'; trial = $false; request = 'accepted'; answer = 'read' }
        Add-End $folder '2027-01-11' 'r1'

        $searches = (Get-Report $folder '2027-01-11').Searches

        $searches.Accepted | Should -Be 2
        $searches.Readable | Should -Be 1
        $searches.MonthTotal | Should -Be 3
    }

    It 'uses Swedish days' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'
        Add-Line $folder '2027-01-11' 'r2' 'run_start' @{ at = '2027-01-11T23:30:00.000Z'; kind = 'morning'; sources = @() }
        Add-Line $folder '2027-01-11' 'r2' 'run_end' @{ at = '2027-01-11T23:40:00.000Z'; status = 'nothing_new' }

        (Get-Report $folder '2027-01-12').Days[0].Status | Should -Be 'covered'
    }

    It 'covers a Swedish day that starts in the previous UTC monthly file' {
        $folder = New-Output
        Add-Start $folder '2027-01-31' 'desktop' 'desktop' -At '2027-01-31T23:30:00Z'
        Add-Line $folder '2027-01-31' 'desktop' 'run_end' @{ at = '2027-01-31T23:45:00Z'; outcome = 'finished' }

        (Get-Report $folder '2027-02-01').Days[0].Status | Should -Be 'covered'
    }

    It 'makes a missing record month unknown even before the report starts' {
        $folder = New-Output
        Add-Session $folder '2027-01-31' 'desktop'
        Add-Morning $folder '2027-03-01' 'morning' @() -Since '2027-01-31T06:00:00Z'

        $report = Get-Report $folder '2027-03-01'

        $report.Windows[0].Complete | Should -BeFalse
        $report.Windows[0].Reason | Should -Match 'Unknown days.*2027-02-01'
    }

    It 'covers five desktop days and two morning days in one week' {
        $folder = New-Output
        foreach ($day in '11', '12') { Add-Session $folder "2027-01-$day" "desktop-$day" }
        Add-Morning $folder '2027-01-13' 'morning-13' @() -Since '2027-01-11T06:00:00Z'
        foreach ($day in '14', '15', '16') { Add-Session $folder "2027-01-$day" "desktop-$day" }
        Add-Morning $folder '2027-01-17' 'morning-17' @() -Since '2027-01-13T06:00:00Z'

        $report = Get-Report $folder '2027-01-11' '2027-01-17'

        $report.CoveredDays | Should -Be 7
        $report.Windows.Count | Should -Be 2
        $report.CompleteWindows | Should -Be 2
    }

    It 'covers a finished plain batch and excludes a stopped desktop day from saved growth' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'desktop' 'desktop'
        Add-Download $folder '2027-01-11' 'desktop' 'https://example.com/stopped'
        Add-Line $folder '2027-01-11' 'desktop' 'run_end' @{ outcome = 'stopped' }
        Add-Start $folder '2027-01-12' 'unfinished' 'desktop'
        Add-Session $folder '2027-01-12' 'plain' 'plain'

        $report = Get-Report $folder '2027-01-11' '2027-01-12'

        $report.Days.Status | Should -Be 'not_covered', 'covered'
        $report.Days[0].Saved | Should -Be 1
        $report.Growth.Saved.PerDay | Should -Be 0
        $report.Growth.SavedDays | Should -Be '2027-01-12'
    }

    It 'reports saves left out of growth when a desktop session crosses Swedish midnight' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'overnight' 'desktop' -At '2027-01-11T22:30:00Z'
        foreach ($time in '22:40:00', '23:15:00') {
            $url = "https://example.com/$time"
            Add-Line $folder '2027-01-11' 'overnight' 'download' @{
                at = "2027-01-11T${time}Z"; url = $url; key = $url; archive_key = $url; outcome = 'saved'
            }
        }
        Add-Line $folder '2027-01-11' 'overnight' 'run_end' @{ at = '2027-01-11T23:30:00Z'; outcome = 'finished' }

        $report = Get-Report $folder '2027-01-11' '2027-01-12'

        $report.Days.Status | Should -Be 'covered', 'no_run'
        $report.Days.Saved | Should -Be 1, 1
        $report.Growth.Saved.PerDay | Should -Be 1
        $note = 'Saved articles left out of growth because their days were not covered: 1.'
        $report.Notes | Should -Contain $note
        (Get-Report $folder '2027-01-11').Notes | Should -Not -Contain $note
    }

    It 'uses a recorded readable search for a skip with <Name>' -ForEach @(
        @{ Name = 'a recent read'; Answer = 'read'; SkipAt = '06:00:00'; Expected = 'covered' }
        @{ Name = 'a read exactly 20 hours before'; Answer = 'read'; SkipAt = '08:00:00'; Expected = 'not_covered' }
        @{ Name = 'no prior read'; Answer = 'unreadable'; SkipAt = '06:00:00'; Expected = 'not_covered' }
    ) {
        $folder = New-Output
        Add-SearchStart $folder '2027-01-11' 'first' 'new'
        Add-Line $folder '2027-01-11' 'first' 'poll' @{
            at = '2027-01-11T12:00:00Z'; source = 'new'; kind = 'Brave'; request = 'accepted'; answer = $Answer
        }
        Add-Line $folder '2027-01-11' 'first' 'run_end' @{ at = '2027-01-11T12:05:00Z'; outcome = 'finished' }
        Add-SearchStart $folder '2027-01-12' 'second' 'new'
        Add-Line $folder '2027-01-12' 'second' 'poll' @{
            at = "2027-01-12T${SkipAt}Z"; source = 'new'; kind = 'Brave'; request = 'skipped'; reason = '20-hour rule'
        }
        Add-Line $folder '2027-01-12' 'second' 'run_end' @{ at = '2027-01-12T08:05:00Z'; outcome = 'finished' }

        (Get-Report $folder '2027-01-12').Days[0].Status | Should -Be $Expected
    }

    It 'requires a readable search when searches are enabled and names a partial failure' {
        $folder = New-Output
        Add-SearchStart $folder '2027-01-11' 'all-failed' 'old', 'new' -Rss 'feed'
        Add-Line $folder '2027-01-11' 'all-failed' 'poll' @{ source = 'old'; kind = 'Brave'; request = 'refused' }
        Add-Line $folder '2027-01-11' 'all-failed' 'poll' @{ source = 'new'; kind = 'Brave'; request = 'skipped'; reason = 'monthly ceiling' }
        Add-Line $folder '2027-01-11' 'all-failed' 'poll' @{ source = 'feed'; kind = 'Rss'; request = 'accepted'; answer = 'read' }
        Add-Line $folder '2027-01-11' 'all-failed' 'run_end' @{ outcome = 'finished' }
        Add-SearchStart $folder '2027-01-12' 'partial' 'old', 'new'
        Add-Line $folder '2027-01-12' 'partial' 'poll' @{ source = 'old'; kind = 'Brave'; request = 'accepted'; answer = 'read' }
        Add-Line $folder '2027-01-12' 'partial' 'poll' @{ source = 'new'; kind = 'Brave'; request = 'accepted'; answer = 'unreadable' }
        Add-Line $folder '2027-01-12' 'partial' 'run_end' @{ outcome = 'finished' }

        $report = Get-Report $folder '2027-01-11' '2027-01-12'

        $report.Days.Status | Should -Be 'not_covered', 'covered'
        $note = '2027-01-12 Search new was not satisfied (run partial).'
        $report.Notes | Should -Contain $note
        (Get-Report $folder '2027-01-11').Notes | Should -Not -Contain $note
        (Get-Report $folder '2027-01-13').Notes | Should -Not -Contain $note
    }

    It 'checks saved origin for an archive document fetched <Name>' -ForEach @(
        @{ Name = 'at the start'; Fetched = '2027-01-11T06:00:00Z'; Saved = $false; Complete = $false }
        @{ Name = 'before the start'; Fetched = '2027-01-11T05:59:59Z'; Saved = $false; Complete = $true }
        @{ Name = 'at the end'; Fetched = '2027-01-14T06:00:00Z'; Saved = $false; Complete = $true }
        @{ Name = 'at an unknown time'; Fetched = ''; Saved = $false; Complete = $false }
        @{ Name = 'at an invalid time'; Fetched = 'bad date'; Saved = $false; Complete = $false }
        @{ Name = 'in the window and saved without an offer'; Fetched = '2027-01-13T06:00:00Z'; Saved = $true; Complete = $true }
    ) {
        $folder = New-Output
        $url = 'https://example.com/carried'
        Add-Session $folder '2027-01-11' 'desktop'
        if ($Saved) { Add-Download $folder '2027-01-13' 'desktop' $url }
        Add-Start $folder '2027-01-14' 'morning'
        Add-End $folder '2027-01-14' 'morning' 'exported' -Since '2027-01-11T06:00:00Z'
        Add-Archive $folder '2027-01-14' $url -Fetched $Fetched

        $report = Get-Report $folder '2027-01-14'

        $report.Windows[0].Complete | Should -Be $Complete
        $report.Windows[0].Documents_unclear | Should -Be 1
        if (-not $Complete) { $report.Windows[0].Reason | Should -Match 'without a saved download' }
    }

    It 'checks unknown days and unreadable source lists before the report starts' {
        $folder = New-Output
        Add-Session $folder '2027-01-11' 'desktop'
        Add-Start $folder '2027-01-12' 'unfinished' 'desktop'
        Add-Line $folder '2027-01-13' 'unreadable' 'run_start' @{ kind = 'desktop'; sources = $null }
        Add-Line $folder '2027-01-13' 'unreadable' 'run_end' @{ outcome = 'finished' }
        Add-Morning $folder '2027-01-14' 'morning' @() -Since '2027-01-11T06:00:00Z'

        $report = Get-Report $folder '2027-01-14'

        $report.Days[0].Status | Should -Be 'covered'
        $report.Windows[0].Complete | Should -BeFalse
        $report.Windows[0].Reason | Should -Match 'Unknown days.*2027-01-12'
        $report.Windows[0].Reason | Should -Match 'unreadable source lists'
        (Get-Report $folder '2027-01-13').Days[0].Status | Should -Be 'not_covered'
    }

    It 'gives the same growth percentage across <Length> days of articles with the same added share' -ForEach @(
        @{ Length = 2; Start = '2027-01-16' }
        @{ Length = 3; Start = '2027-01-15' }
    ) {
        $folder = New-Output
        Add-Session $folder '2027-01-11' 'desktop'
        Add-Morning $folder $Start 'empty' @() -Since '2027-01-11T06:00:00Z'
        Add-Start $folder '2027-01-18' 'morning'
        $urls = foreach ($number in 1..$Length) {
            foreach ($source in 'old', 'new') {
                $url = "https://example.com/$source-$number"
                Add-Offer $folder '2027-01-18' 'morning' $source $url
                Add-Download $folder '2027-01-18' 'morning' $url
                $url
            }
        }
        Add-End $folder '2027-01-18' 'morning' 'exported' -Since "${Start}T06:00:00Z"
        Add-Archive $folder '2027-01-18' $urls

        $report = Get-Report $folder $Start '2027-01-18'

        $report.Windows[1].Days | Should -Be $Length
        $report.Windows[1].Documents_only_added | Should -Be $Length
        $report.Windows[1].Words_only_added | Should -Be ($Length * 7)
        $report.Growth.Documents.LowPercent | Should -Be 100
        $report.Growth.Documents.HighPercent | Should -Be 100
    }

    It 'leaves a mixed window out of growth and ignores trial source changes' {
        $folder = New-Output
        Add-Session $folder '2027-01-11' 'desktop'
        Add-Start $folder '2027-01-12' 'changed' 'desktop' @{ old = 'f1'; new = 'f2'; extra = 'f3' }
        Add-Line $folder '2027-01-12' 'changed' 'run_end' @{ outcome = 'finished' }
        Add-Morning $folder '2027-01-14' 'mixed' 'https://example.com/mixed' -Since '2027-01-11T06:00:00Z'
        $sources = @(
            @{ id = 'old'; kind = 'Rss'; trial = $false; fingerprint = 'f1' }
            @{ id = 'new'; kind = 'Rss'; trial = $false; fingerprint = 'f2' }
            @{ id = 'trial'; kind = 'Brave'; trial = $true; fingerprint = 'f3' }
        )
        Add-Line $folder '2027-01-15' 'trial' 'run_start' @{ kind = 'desktop'; sources = $sources }
        Add-Line $folder '2027-01-15' 'trial' 'run_end' @{ outcome = 'finished' }
        Add-Morning $folder '2027-01-17' 'second' 'https://example.com/b' -Since '2027-01-14T06:00:00Z'
        Add-Morning $folder '2027-01-21' 'third' 'https://example.com/c' 'new' -Since '2027-01-17T06:00:00Z'

        $report = Get-Report $folder '2027-01-14' '2027-01-21'

        $report.CompleteWindows | Should -Be 3
        $report.Windows.Mixed | Should -Be $true, $false, $false
        ($report.Days | Where-Object Day -EQ '2027-01-15').Status | Should -Be 'covered'
        $report.Growth.ArchiveWindows | Should -Be 'archive-20270121T060000.000Z.md', 'archive-20270117T060000.000Z.md'
        $report.Growth.Documents.LowPercent | Should -Be 100
    }

    It 'compares fingerprints of runs inside the window and allows a change before its first run' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'previous' @()
        $changed = @{ old = 'f1'; new = 'changed' }
        Add-Start $folder '2027-01-12' 'desktop' 'desktop' $changed
        Add-Line $folder '2027-01-12' 'desktop' 'run_end' @{ outcome = 'finished' }
        Add-Start $folder '2027-01-14' 'stable' 'morning' $changed
        Add-End $folder '2027-01-14' 'stable' 'exported' -Since '2027-01-11T06:00:00Z'
        Add-Archive $folder '2027-01-14' @()
        Add-Start $folder '2027-01-14' 'after-window' 'desktop' @{ old = 'f1'; new = 'later' } -At '2027-01-14T12:00:00Z'
        Add-Line $folder '2027-01-14' 'after-window' 'run_end' @{ outcome = 'finished'; at = '2027-01-14T12:05:00Z' }
        Add-Start $folder '2027-01-15' 'desktop-changed' 'desktop' $changed
        Add-Line $folder '2027-01-15' 'desktop-changed' 'run_end' @{ outcome = 'finished' }
        Add-Morning $folder '2027-01-18' 'mixed' @() -Since '2027-01-14T06:00:00Z'

        $report = Get-Report $folder '2027-01-14' '2027-01-18'

        $report.CompleteWindows | Should -Be 2
        $report.Windows.Mixed | Should -Be $false, $true
    }

    It 'uses the last seven covered days and the latest sufficient archive windows' {
        $folder = New-Output
        foreach ($day in 11..21) {
            if ($day -in 13, 16, 20) { continue }
            Add-Session $folder "2027-01-$day" "desktop-$day"
        }
        Add-Morning $folder '2027-01-13' 'first' 'https://example.com/a' -Since '2027-01-11T06:00:00Z'
        Add-Morning $folder '2027-01-16' 'second' 'https://example.com/b' -Since '2027-01-13T06:00:00Z'
        Add-Morning $folder '2027-01-20' 'third' 'https://example.com/c' -Since '2027-01-16T06:00:00Z'

        $report = Get-Report $folder '2027-01-11' '2027-01-22'

        $report.Days[-1].Status | Should -Be 'unknown'
        $report.Growth.SavedDays.Count | Should -Be 11
        $report.GrowthLastSeven.SavedDays.Count | Should -Be 7
        $report.GrowthLastSeven.SavedDays[0] | Should -Be '2027-01-15'
        $report.Growth.ArchiveDays | Should -Be 9
        $report.GrowthLastSeven.ArchiveDays | Should -Be 7
        $report.GrowthLastSeven.ArchiveWindows.Count | Should -Be 2
    }

    It 'counts a longer archive from the same start as one complete window' {
        $folder = New-Output
        Add-Session $folder '2027-01-01' 'desktop'
        Add-Morning $folder '2027-01-08' 'first' 'https://example.com/a' -Since '2027-01-01T06:00:00Z'
        Add-Start $folder '2027-01-09' 'repeat'
        Add-End $folder '2027-01-09' 'repeat' 'exported' -Since '2027-01-01T06:00:00Z'
        Add-Archive $folder '2027-01-09' 'https://example.com/a'

        $report = Get-Report $folder '2027-01-08' '2027-01-09'
        $report.CompleteWindows | Should -Be 1
        $report.Windows.Superseded | Should -Be $true, $false
        $report.Growth.ArchiveDays | Should -Be 8
        $report.Growth.ArchiveWindows | Should -Be 'archive-20270109T060000.000Z.md'
        $report.Growth.Documents | Should -BeNullOrEmpty
        $report.GrowthLastSeven.Words | Should -BeNullOrEmpty
    }

    It 'counts documents in the chosen archives when the first copy is <Name>' -ForEach @(
        @{ Name = 'superseded'; From = '2027-01-04'; Recent = $true; Cut = $false }
        @{ Name = 'before the report'; From = '2027-01-08'; Recent = $false; Cut = $false }
        @{ Name = 'incomplete'; From = '2027-01-04'; Recent = $false; Cut = $true }
    ) {
        $folder = New-Output
        $articles = @{}
        foreach ($day in 4..12) {
            $date = '2027-01-{0:00}' -f $day
            Add-Start $folder $date "desktop-$day" 'desktop'
            $articles[$day] = foreach ($source in 'old', 'new') {
                if ($source -eq 'new' -and $day -gt 6) { continue }
                foreach ($number in 1..6) {
                    $url = "https://example.com/$day/$source/$number"
                    Add-Offer $folder $date "desktop-$day" $source $url
                    Add-Download $folder $date "desktop-$day" $url
                    $url
                }
            }
            Add-Line $folder $date "desktop-$day" 'run_end' @{ outcome = 'finished' }
            if ($day -in 7, 8, 12) {
                $start = if ($day -eq 12) { 8 } else { 4 }
                $since = '2027-01-{0:00}T06:00:00Z' -f $start
                $urls = foreach ($included in $start..$day) { $articles[$included] }
                Add-Start $folder $date "archive-$day"
                Add-End $folder $date "archive-$day" 'exported' -Since $since
                Add-Archive $folder $date $urls
            }
        }
        if ($Cut) {
            $copy = Join-Path $folder '.archive_history\archive-20270107T060000.000Z.md'
            [IO.File]::WriteAllText($copy, [IO.File]::ReadAllText($copy).Replace('===== INDEX END =====', ''))
        }

        $report = Get-Report $folder $From '2027-01-12'
        $growth = if ($Recent) { $report.GrowthLastSeven } else { $report.Growth }

        $report.CompleteWindows | Should -Be 2
        $growth.ArchiveWindows | Should -Be 'archive-20270112T060000.000Z.md', 'archive-20270108T060000.000Z.md'
        $growth.ArchiveDays | Should -Be 8
        $growth.Documents.PerDay | Should -Be 9.0
        $growth.Documents.LowPercent | Should -Be 33.3
        $growth.Documents.HighPercent | Should -Be 33.3
        $window = $report.Windows | Where-Object Day -EQ '2027-01-08'
        $window.Documents | Should -Be 48
        $window.Documents_only_added | Should -Be 18
        ($report.Days | Where-Object Day -EQ '2027-01-08').Documents | Should -Be 6
    }

    It 'excludes a repeated <Name> article already in a kept copy ending at the window start' -ForEach @(
        @{ Name = 'undated'; Fetched = '' }
        @{ Name = 'older'; Fetched = '2027-01-10T12:00:00Z' }
    ) {
        $folder = New-Output
        $url = 'https://example.com/carried'
        Add-Session $folder '2027-01-10' 'desktop'
        Add-Morning $folder '2027-01-11' 'previous' $url -Since '2027-01-10T06:00:00Z'
        $copy = Join-Path $folder '.archive_history\archive-20270111T060000.000Z.md'
        [IO.File]::WriteAllText($copy, [IO.File]::ReadAllText($copy).Replace('===== INDEX END =====', ''))
        Add-Morning $folder '2027-01-15' 'first' 'https://example.com/a' -Since '2027-01-11T06:00:00Z'
        Add-Archive $folder '2027-01-15' $url, 'https://example.com/a' -Fetched $Fetched
        Add-Morning $folder '2027-01-18' 'second' 'https://example.com/b' 'new' -Since '2027-01-15T06:00:00Z'

        $report = Get-Report $folder '2027-01-15' '2027-01-18'

        $report.Windows[0].Documents | Should -Be 1
        $report.Growth.Documents.PerDay | Should -Be 0.3
        $report.Growth.Documents.LowPercent | Should -Be 100
    }

    It 'counts whole calendar days across overlapping windows with slightly earlier clock times' {
        $folder = New-Output
        Add-Session $folder '2027-01-11' 'desktop'
        Add-Morning $folder '2027-01-15' 'first' 'https://example.com/a' 'new' -Since '2027-01-11T06:00:00Z'
        Add-Morning $folder '2027-01-17' 'overlap' 'https://example.com/a' -Since '2027-01-12T06:00:00Z'

        $report = Get-Report $folder '2027-01-15' '2027-01-17'
        $report.CompleteWindows | Should -Be 2
        $report.Growth.ArchiveDays | Should -Be 6
        $report.Growth.Documents | Should -BeNullOrEmpty

        Add-Start $folder '2027-01-18' 'early' -At '2027-01-18T05:50:00Z'
        Add-End $folder '2027-01-18' 'early' 'exported' -Since '2027-01-15T06:00:00Z' -Until '2027-01-18T05:59:00Z'
        Add-Archive $folder '2027-01-18' 'https://example.com/a' -Time '055900'

        $report = Get-Report $folder '2027-01-15' '2027-01-18'
        $report.Growth.ArchiveDays | Should -Be 7
        $report.GrowthLastSeven.ArchiveDays | Should -Be 7
        $report.Growth.Documents.PerDay | Should -Be 0.1
        $report.Growth.Documents.LowPercent | Should -BeNullOrEmpty
        $report.Windows[1].Documents_unchanged | Should -Be 1
        $report.GrowthLastSeven.ArchiveWindows.Count | Should -Be 3
    }

    It 'prints a readable report and changes nothing' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://example.com/a'
        Add-Start $folder '2027-01-12' 'r2'
        Get-Report $folder '2027-01-11' | Out-Null
        $before = Get-ChildItem $folder -Recurse -File -Force | Get-FileHash | ForEach-Object Hash

        $text = & $script:reportScript -OutputDirectory $folder -From '2027-01-11' -To '2027-01-12' -Classes (Join-Path $folder 'classes.json') | Out-String

        $text | Should -Match 'Covered days: 1 of 2'
        $text | Should -Match 'Archive windows'
        $text | Should -Match 'Unknown window start'
        $text | Should -Match 'not enough archives'
        $text | Should -Match 'unknown'
        Get-ChildItem $folder -Recurse -File -Force | Get-FileHash | ForEach-Object Hash | Should -Be $before
    }
}
