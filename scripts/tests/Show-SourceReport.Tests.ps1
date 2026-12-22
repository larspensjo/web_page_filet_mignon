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
            outcome = $null; request = $null; answer = $null; status = $null; until_utc = $null
        }
        foreach ($name in $Fields.Keys) { $line[$name] = $Fields[$name] }
        $file = Join-Path $Folder ".source_log-$($line.at.Substring(0, 7)).jsonl"
        [IO.File]::AppendAllText($file, ($line | ConvertTo-Json -Depth 5 -Compress) + "`n")
    }

    function Add-Start([string]$Folder, [string]$Day, [string]$Run, [string]$Kind = 'morning', [hashtable]$Settings = @{ old = 'f1'; new = 'f2' }) {
        $sources = @($Settings.Keys | ForEach-Object { @{ id = $_; kind = 'Rss'; trial = $false; fingerprint = $Settings[$_] } })
        Add-Line $Folder $Day $Run 'run_start' @{ kind = $Kind; sources = $sources }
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

    function Add-End([string]$Folder, [string]$Day, [string]$Run, [string]$Status = 'nothing_new') {
        $until = if ($Status -eq 'exported') { "${Day}T06:00:00Z" } else { $null }
        Add-Line $Folder $Day $Run 'run_end' @{ outcome = 'finished'; status = $Status; until_utc = $until }
    }

    function Add-Archive([string]$Folder, [string]$Day, [string[]]$Urls, [string]$Body = 'one two three', [string]$Suffix = '') {
        $text = ''
        foreach ($url in $Urls) {
            $text += "===== DOC START =====`nurl: $url`ntokens: 9000`n`n$Body`n===== DOC END =====`n`n"
        }
        $text += "===== ARCHIVE INDEX =====`nexport_schema: 2`ndoc_count: $($Urls.Count)`n===== INDEX END =====`n"
        $name = "archive-$($Day.Replace('-', ''))T060000.000Z$Suffix.md"
        [IO.File]::WriteAllText((Join-Path $Folder ".archive_history\$name"), $text)
    }

    function Add-Morning([string]$Folder, [string]$Day, [string]$Run, [string[]]$Urls, [string]$Source = 'old') {
        Add-Start $Folder $Day $Run
        foreach ($url in $Urls) {
            Add-Offer $Folder $Day $Run $Source $url
            Add-Download $Folder $Day $Run $url
        }
        Add-End $Folder $Day $Run 'exported'
        Add-Archive $Folder $Day $Urls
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
        foreach ($name in 'saved', 'failed', 'blocked') { Add-Offer $folder '2027-01-11' 'r1' 'new' "https://x.test/$name" }
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://x.test/held' 'held_back'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://x.test/trial' 'trial'
        Add-Line $folder '2027-01-11' 'r1' 'intake' @{ source = 'new'; url = 'https://x.test/blocked'; key = 'https://x.test/blocked'; outcome = 'blocked' }
        Add-Download $folder '2027-01-11' 'r1' 'https://x.test/saved'
        Add-Download $folder '2027-01-11' 'r1' 'https://x.test/failed' 'failed'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://x.test/saved'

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
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://x.test/a'
        Add-Offer $folder '2027-01-11' 'r1' 'old' 'https://x.test/a' $Outcome
        Add-Download $folder '2027-01-11' 'r1' 'https://x.test/a'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://x.test/a'

        $report = Get-Report $folder '2027-01-11'

        (Get-Source $report 'new').InArchive | Should -Be 1
        (Get-Source $report 'old').InArchive | Should -Be 1
        (Get-Source $report 'new').OnlyAdded | Should -Be 0
        $report.Days[0]."Documents_$Group" | Should -Be 1
    }

    It 'credits a download held over to the next run to the source of the first run' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://x.test/late'
        Add-Download $folder '2027-01-11' 'r1' 'https://x.test/late' 'deferred'
        Add-End $folder '2027-01-11' 'r1'
        Add-Start $folder '2027-01-12' 'r2'
        Add-Download $folder '2027-01-12' 'r2' 'https://x.test/late'
        Add-End $folder '2027-01-12' 'r2' 'exported'
        Add-Archive $folder '2027-01-12' 'https://x.test/late'

        $new = Get-Source (Get-Report $folder '2027-01-12') 'new'

        $new.Offered | Should -Be 0
        $new.Saved | Should -Be 1
        $new.OnlyAdded | Should -Be 1
    }

    It 'follows a redirect to the archived article' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://short.test/1'
        Add-Download $folder '2027-01-11' 'r1' 'https://short.test/1' 'saved' 'https://x.test/Story'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://x.test/Story'

        (Get-Source (Get-Report $folder '2027-01-11') 'new').OnlyAdded | Should -Be 1
    }

    It 'gives nobody credit when two addresses differ only in case' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://x.test/AbC'
        Add-Offer $folder '2027-01-11' 'r1' 'old' 'https://x.test/aBc'
        Add-Download $folder '2027-01-11' 'r1' 'https://x.test/AbC'
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' 'https://x.test/AbC'

        $report = Get-Report $folder '2027-01-11'

        (Get-Source $report 'new').Saved | Should -Be 0
        (Get-Source $report 'new').InArchive | Should -Be 0
        $report.Days[0].Documents_unclear | Should -Be 1
    }

    It 'counts an article once over two runs on one day and a replayed archive' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'
        Add-Start $folder '2027-01-11' 'r2'
        Add-Offer $folder '2027-01-11' 'r2' 'new' 'https://x.test/b'
        Add-Download $folder '2027-01-11' 'r2' 'https://x.test/b'
        Add-End $folder '2027-01-11' 'r2' 'exported'
        Add-Archive $folder '2027-01-11' 'https://x.test/a', 'https://x.test/b' -Suffix '-2'

        $report = Get-Report $folder '2027-01-11'

        $report.CompleteDays | Should -Be 1
        $report.Days[0].Documents | Should -Be 2
        $report.Days[0].Documents_unchanged | Should -Be 1
        $report.Days[0].Documents_only_added | Should -Be 1
    }

    It 'does not count an article again on a later day' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'
        Add-Morning $folder '2027-01-12' 'r2' 'https://x.test/a'

        (Get-Report $folder '2027-01-12').Days[0].Documents | Should -Be 0
    }

    It 'counts a skipped day in averages but not as complete' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'
        Add-Morning $folder '2027-01-13' 'r2' 'https://x.test/b', 'https://x.test/c'

        $report = Get-Report $folder '2027-01-11' '2027-01-13'

        $report.Days.Status | Should -Be 'complete', 'skipped', 'complete'
        $report.CompleteDays | Should -Be 2
        $report.CountedDays | Should -Be 3
        $report.Growth.Documents.PerDay | Should -Be 1
    }

    It 'shows a day as unknown, never zero, for <Name>' -ForEach @(
        @{ Name = 'a run without an end'; Break = { param($Folder) Add-Start $Folder '2027-01-12' 'r2' } }
        @{ Name = 'a missing archive copy'; Break = { param($Folder) Add-Start $Folder '2027-01-12' 'r2'; Add-End $Folder '2027-01-12' 'r2' 'exported' } }
        @{ Name = 'a cut archive copy'; Break = {
                param($Folder)
                Add-Morning $Folder '2027-01-12' 'r2' 'https://x.test/b'
                $copy = Join-Path $Folder '.archive_history\archive-20270112T060000.000Z.md'
                [IO.File]::WriteAllText($copy, [IO.File]::ReadAllText($copy).Substring(0, 40))
            }
        }
        @{ Name = 'a damaged line'; Break = {
                param($Folder)
                Add-Start $Folder '2027-01-12' 'r2'
                [IO.File]::AppendAllText((Join-Path $Folder '.source_log-2027-01.jsonl'), "{`"at`":`"2027`n")
                Add-End $Folder '2027-01-12' 'r2'
            }
        }
    ) {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'
        & $Break $folder
        Add-Morning $folder '2027-01-13' 'r3' 'https://x.test/c'

        $report = Get-Report $folder '2027-01-11' '2027-01-13'

        $report.Days.Status | Should -Be 'complete', 'unknown', 'complete'
        $report.Days[1].Saved | Should -BeNullOrEmpty
        $report.Days[1].Documents | Should -BeNullOrEmpty
        $report.CountedDays | Should -Be 2
    }

    It 'treats days before the record began as unknown' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'

        (Get-Report $folder '2027-01-10' '2027-01-11').Days.Status | Should -Be 'unknown', 'complete'
    }

    It 'calls a source unknown when its settings differ from the baseline' {
        $folder = New-Output
        Add-Morning $folder '2027-01-04' 'r1' 'https://x.test/a'
        Add-Start $folder '2027-01-11' 'r2' 'morning' @{ old = 'changed'; new = 'f2' }
        Add-Offer $folder '2027-01-11' 'r2' 'old' 'https://x.test/b'
        Add-Download $folder '2027-01-11' 'r2' 'https://x.test/b'
        Add-End $folder '2027-01-11' 'r2' 'exported'
        Add-Archive $folder '2027-01-11' 'https://x.test/b'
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
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'

        $day = (Get-Report $folder '2027-01-11').Days[0]

        # url: and its value, tokens: and its value, and three words of summary.
        $day.Words | Should -Be 7
        $day.Characters | Should -Be "url: https://x.test/a`ntokens: 9000`n`none two three`n".Length
    }

    It 'gives growth as a range from proven to possible additions' {
        $folder = New-Output
        Add-Start $folder '2027-01-11' 'r1'
        $urls = foreach ($number in 1..4) { "https://x.test/old$number" }
        foreach ($url in $urls) { Add-Offer $folder '2027-01-11' 'r1' 'old' $url }
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://x.test/added'
        Add-Offer $folder '2027-01-11' 'r1' 'new' 'https://x.test/maybe'
        Add-Offer $folder '2027-01-11' 'r1' 'old' 'https://x.test/maybe' 'held_back'
        $urls += 'https://x.test/added', 'https://x.test/maybe'
        foreach ($url in $urls) { Add-Download $folder '2027-01-11' 'r1' $url }
        Add-End $folder '2027-01-11' 'r1' 'exported'
        Add-Archive $folder '2027-01-11' $urls

        $growth = (Get-Report $folder '2027-01-11').Growth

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
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'
        Add-Line $folder '2027-01-11' 'r2' 'run_start' @{ at = '2027-01-11T23:30:00.000Z'; kind = 'morning'; sources = @() }
        Add-Line $folder '2027-01-11' 'r2' 'run_end' @{ at = '2027-01-11T23:40:00.000Z'; status = 'nothing_new' }

        (Get-Report $folder '2027-01-12').Days[0].Status | Should -Be 'complete'
    }

    It 'prints a readable report and changes nothing' {
        $folder = New-Output
        Add-Morning $folder '2027-01-11' 'r1' 'https://x.test/a'
        Add-Start $folder '2027-01-12' 'r2'
        Get-Report $folder '2027-01-11' | Out-Null
        $before = Get-ChildItem $folder -Recurse -File -Force | Get-FileHash | ForEach-Object Hash

        $text = & $script:reportScript -OutputDirectory $folder -From '2027-01-11' -To '2027-01-12' -Classes (Join-Path $folder 'classes.json') | Out-String

        $text | Should -Match 'Complete days: 1 of 2'
        $text | Should -Match 'unknown'
        Get-ChildItem $folder -Recurse -File -Force | Get-FileHash | ForEach-Object Hash | Should -Be $before
    }
}
