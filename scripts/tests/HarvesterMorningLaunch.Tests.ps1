#Requires -Version 7.0
Set-StrictMode -Version Latest

BeforeAll {
    Import-Module (Join-Path $PSScriptRoot '..\lib\HarvesterLaunch.psm1') -Force

    function New-MorningTestCase {
        param([string]$TestRoot, [switch]$MissingBinary)

        $root = Join-Path $TestRoot ([guid]::NewGuid().ToString())
        $repository = Join-Path $root 'main repository'
        $binary = Join-Path $repository 'target\debug\harvester_batch.exe'
        $target = Join-Path $root 'portfolio archive.md'
        New-Item -ItemType Directory -Path (Split-Path -Parent $binary) -Force | Out-Null
        if (-not $MissingBinary) { New-Item -ItemType File -Path $binary | Out-Null }

        $commit = 'a' * 40
        $childResult = 'HARVESTER_RESULT {"status":"nothing_new","commit":"' + $commit + '"}'
        $responses = @{
            'rev-parse --show-toplevel' = @{ Code = 0; Output = $repository.Replace('\', '/') }
            'rev-parse --verify HEAD' = @{ Code = 0; Output = $commit }
            'symbolic-ref --quiet HEAD' = @{ Code = 0; Output = 'refs/heads/main' }
            'status' = @{ Code = 0; Output = @() }
            'cargo' = @{ Code = 0; Output = @() }
            'child' = @{ Code = 10; Output = @('child output', $childResult) }
        }
        $calls = [System.Collections.Generic.List[object]]::new()
        $runner = {
            param($Command, $ArgumentList, $WorkingDirectory, $ExitCode, $Environment)

            $step = switch -CaseSensitive ($Command) {
                'git' { if ($ArgumentList[0] -ceq 'status') { 'status' } else { $ArgumentList -join ' ' } }
                'cargo' { 'cargo' }
                default { if ($Command -ceq $binary) { 'child' } else { $Command } }
            }
            $calls.Add([pscustomobject]@{
                Command = $Command
                Arguments = $ArgumentList
                Directory = $WorkingDirectory
                Environment = $Environment
                Step = $step
            })
            if (-not $responses.ContainsKey($step)) { throw "Unexpected process: $Command $ArgumentList" }
            $response = $responses[$step]
            if ($response.ContainsKey('StartError')) { throw $response.StartError }
            # AfterBuild replaces git answers once cargo has run.
            if ($step -ceq 'cargo' -and $response.ContainsKey('AfterBuild')) {
                foreach ($key in $response.AfterBuild.Keys) { $responses[$key] = $response.AfterBuild[$key] }
            }
            $response.Output
            $ExitCode.Value = $response.Code
        }.GetNewClosure()

        [pscustomobject]@{
            Repository = $repository
            Binary = $binary
            Target = $target
            Commit = $commit
            Responses = $responses
            Calls = $calls
            ChildResult = $childResult
            Parameters = @{
                RepositoryRoot = $repository
                ProcessRunner = $runner
                EnvironmentVariableProbe = {}
            }
        }
    }

    function Assert-MorningFailure {
        param($Output, [string]$Status, [string]$Reason, $Commit)

        $Output.Count | Should -Be 1
        $Output[0] | Should -Match '^HARVESTER_RESULT \{[^\r\n]*\}$'
        $Output[0] | Should -Not -Match '[^\x20-\x7e]'
        $result = $Output[0].Substring('HARVESTER_RESULT '.Length) | ConvertFrom-Json
        $expected = [ordered]@{
            v = 2
            status = $Status
            articles = 0
            path = $null
            previous_kept = $null
            previous_superseded = $false
            cost_usd = $null
            cost_basis = 'openai_price_table'
            archive_schema = 2
            since_utc = $null
            until_utc = $null
            failed_sources = 0
            left_out_articles = 0
            left_out = @()
            lock_holder = $null
            reason = $Reason
            commit = $Commit
        }
        ($result.PSObject.Properties.Name -join ',') | Should -BeExactly ($expected.Keys -join ',')
        ($result.left_out -is [array]) | Should -BeTrue
        $result.left_out.Count | Should -Be 0
        $result.left_out_articles | Should -Be $result.left_out.Count
        $Output[0] | Should -BeExactly ('HARVESTER_RESULT ' + ($expected | ConvertTo-Json -Compress))
    }

    function Assert-MorningGitSafety {
        param($Calls)
        foreach ($call in $Calls | Where-Object Command -CEQ 'git') {
            @('rev-parse', 'symbolic-ref', 'status') | Should -Contain $call.Arguments[0]
        }
    }
}

AfterAll {
    Remove-Module HarvesterLaunch -ErrorAction SilentlyContinue
}

Describe 'Harvester morning launch policy' {
    BeforeEach {
        Mock -ModuleName HarvesterLaunch Set-HarvesterLaunchUtf8ProcessEncoding {}
        $fixture = New-MorningTestCase $TestDrive
        $code = -1
    }

    AfterEach {
        Assert-MorningGitSafety $fixture.Calls
    }

    It 'refuses <name> before running git or cargo' -ForEach @(
        @{ name = 'an unknown flag'; inputArguments = @('--force-unlock'); reason = 'invalid_arguments' }
        @{ name = 'a misspelled flag'; inputArguments = @('--ARCHIVE-OUT', '<target>'); reason = 'invalid_arguments' }
        @{ name = 'an extra argument'; inputArguments = @('--archive-out', '<target>', '--force-unlock'); reason = 'invalid_arguments' }
        @{ name = 'an extra argument after the equals form'; inputArguments = @('--archive-out=<target>', 'extra'); reason = 'invalid_arguments' }
        @{ name = 'a missing value'; inputArguments = @('--archive-out'); reason = 'invalid_arguments' }
        @{ name = 'an empty equals value'; inputArguments = @('--archive-out='); reason = 'invalid_arguments' }
        @{ name = 'a split drive without a leading backslash in the rest'; inputArguments = @('--archive-out=C', 'Users\x\archive.md'); reason = 'invalid_arguments' }
        @{ name = 'a relative path'; inputArguments = @('--archive-out', 'archive.md'); reason = 'invalid_archive_out' }
        @{ name = 'a drive-relative path'; inputArguments = @('--archive-out=C:archive.md'); reason = 'invalid_archive_out' }
        @{ name = 'a root-relative path'; inputArguments = @('--archive-out', '\archive.md'); reason = 'invalid_archive_out' }
    ) {
        $params = $fixture.Parameters
        $argumentList = @($inputArguments | ForEach-Object { $_.Replace('<target>', $fixture.Target) })
        $output = @(Invoke-HarvesterMorningLaunch @params -ArgumentList $argumentList -ExitCode ([ref]$code))

        $fixture.Calls.Count | Should -Be 0
        $code | Should -Be 2
        Assert-MorningFailure $output 'usage_error' $reason
    }

    It 'checks the folder, builds, checks again and runs, in that order' {
        $params = $fixture.Parameters
        Invoke-HarvesterMorningLaunch @params -ArgumentList @('--archive-out', $fixture.Target) -ExitCode ([ref]$code) | Out-Null

        $check = @('rev-parse --show-toplevel', 'rev-parse --verify HEAD', 'symbolic-ref --quiet HEAD', 'status')
        ($fixture.Calls.Step -join '|') | Should -BeExactly (($check + 'cargo' + $check + 'child') -join '|')
        foreach ($call in $fixture.Calls) { $call.Directory | Should -BeExactly $fixture.Repository }
        $fixture.Calls[3].Environment.GIT_OPTIONAL_LOCKS | Should -BeExactly '0'
        $code | Should -Be 10
    }

    It 'stops before building with <name>' -ForEach @(
        @{ name = 'a non-repository'; step = 'rev-parse --show-toplevel'; response = @{ Code = 128; Output = @() }; count = 1; reason = 'checkout_unreadable'; message = '*Git could not read*' }
        @{ name = 'a mismatched top level'; step = 'rev-parse --show-toplevel'; response = @{ Code = 0; Output = 'C:\other' }; count = 1; reason = 'checkout_unreadable'; message = '*Git could not read*' }
        @{ name = 'git missing'; step = 'rev-parse --show-toplevel'; response = @{ StartError = 'git not found' }; count = 1; reason = 'checkout_unreadable'; message = '*Git could not read*' }
        @{ name = 'an unreadable HEAD'; step = 'rev-parse --verify HEAD'; response = @{ Code = 128; Output = @() }; count = 2; reason = 'checkout_unreadable'; message = '*Git could not read*' }
        @{ name = 'another branch'; step = 'symbolic-ref --quiet HEAD'; response = @{ Code = 0; Output = 'refs/heads/feature/x' }; count = 3; reason = 'not_on_main'; message = "*it is on 'feature/x'. Switch back to main*" }
        @{ name = 'a detached HEAD'; step = 'symbolic-ref --quiet HEAD'; response = @{ Code = 1; Output = @() }; count = 3; reason = 'not_on_main'; message = '*it is not on any branch. Switch back to main*' }
        @{ name = 'a failed status'; step = 'status'; response = @{ Code = 128; Output = @() }; count = 4; reason = 'checkout_unreadable'; message = '*Git could not read*' }
        @{ name = 'one code change'; step = 'status'; response = @{ Code = 0; Output = ' M crates/a.rs' }; count = 4; reason = 'uncommitted_code'; message = '*(1 path: crates/a.rs)*uncommitted docs are fine*' }
        @{ name = 'several code changes'; step = 'status'; response = @{ Code = 0; Output = @(' M crates/a.rs', '?? new.rs') }; count = 4; reason = 'uncommitted_code'; message = '*(2 paths, for example crates/a.rs)*' }
    ) {
        $fixture.Responses[$step] = $response
        $params = $fixture.Parameters
        $output = @(Invoke-HarvesterMorningLaunch @params -ArgumentList @('--archive-out', $fixture.Target) -ExitCode ([ref]$code) -InformationVariable said 6>$null)

        $fixture.Calls.Count | Should -Be $count
        $code | Should -Be 23
        ($said -join "`n") | Should -BeLike "[[]morning-archive] $message"
        $expectedCommit = if ($count -ge 3) { $fixture.Commit }
        Assert-MorningFailure $output 'update_failed' $reason $expectedCommit
    }

    It 'does not run the build when <name> during it' -ForEach @(
        @{ name = 'main moves'; after = @{ 'rev-parse --verify HEAD' = @{ Code = 0; Output = ('d' * 40) } } }
        @{ name = 'code is edited'; after = @{ 'status' = @{ Code = 0; Output = ' M crates/a.rs' } } }
        @{ name = 'the branch changes'; after = @{ 'symbolic-ref --quiet HEAD' = @{ Code = 0; Output = 'refs/heads/other' } } }
    ) {
        $fixture.Responses['cargo'].AfterBuild = $after
        $params = $fixture.Parameters
        $output = @(Invoke-HarvesterMorningLaunch @params -ArgumentList @('--archive-out', $fixture.Target) -ExitCode ([ref]$code) -InformationVariable said 6>$null)

        $fixture.Calls.Step | Should -Contain 'cargo'
        $fixture.Calls.Step | Should -Not -Contain 'child'
        $code | Should -Be 23
        ($said -join "`n") | Should -BeLike '*changed while the morning run was building*'
        Assert-MorningFailure $output 'update_failed' 'changed_during_build' $fixture.Commit
    }

    It 'stops after a failed cargo build' {
        $fixture.Responses['cargo'].Code = 101
        $params = $fixture.Parameters
        $output = @(Invoke-HarvesterMorningLaunch @params -ArgumentList @('--archive-out', $fixture.Target) -ExitCode ([ref]$code))

        $fixture.Calls[-1].Command | Should -BeExactly 'cargo'
        $fixture.Calls.Step | Should -Not -Contain 'child'
        $code | Should -Be 24
        Assert-MorningFailure $output 'build_failed' 'cargo_failed' $fixture.Commit
    }

    It 'stops if cargo succeeds without the binary' {
        $fixture = New-MorningTestCase $TestDrive -MissingBinary
        $params = $fixture.Parameters
        $output = @(Invoke-HarvesterMorningLaunch @params -ArgumentList @('--archive-out', $fixture.Target) -ExitCode ([ref]$code))

        $fixture.Calls[-1].Command | Should -BeExactly 'cargo'
        $fixture.Calls.Step | Should -Not -Contain 'child'
        $code | Should -Be 24
        Assert-MorningFailure $output 'build_failed' 'binary_missing' $fixture.Commit
    }

    It 'reports a child startup exception as a build failure' {
        $fixture.Responses['child'].StartError = 'Access is denied.'
        $params = $fixture.Parameters
        $output = @(Invoke-HarvesterMorningLaunch @params -ArgumentList @('--archive-out', $fixture.Target) -ExitCode ([ref]$code) *>&1)

        $fixture.Calls[-1].Command | Should -BeExactly $fixture.Binary
        $code | Should -Be 24
        Assert-MorningFailure $output 'build_failed' 'child_start_failed' $fixture.Commit
    }

    It 'builds only the morning batch and passes through the child output and exit code for <form>' -ForEach @(
        @{ form = 'the space-separated form'; inputArguments = @('--archive-out', '<target>'); expectedTarget = '<target>'; childCode = 10 }
        @{ form = 'the equals form'; inputArguments = @('--archive-out=<target>'); expectedTarget = '<target>'; childCode = 21 }
        @{
            form = 'the drive-colon split from pwsh -File'
            inputArguments = @('--archive-out=c', '\Users\x\portfolio archive.md')
            expectedTarget = 'c:\Users\x\portfolio archive.md'
            childCode = 10
        }
    ) {
        $fixture.Responses['child'].Code = $childCode
        $params = $fixture.Parameters
        $argumentList = @($inputArguments | ForEach-Object { $_.Replace('<target>', $fixture.Target) })
        $output = @(Invoke-HarvesterMorningLaunch @params -ArgumentList $argumentList -ExitCode ([ref]$code) *>&1)

        $build = $fixture.Calls | Where-Object Step -CEQ 'cargo'
        $build.Command | Should -BeExactly 'cargo'
        ($build.Arguments -join '|') | Should -BeExactly 'build|--locked|-p|harvester_batch|--bin|harvester_batch'
        $build.Directory | Should -BeExactly $fixture.Repository
        $build.Environment.Count | Should -Be 1
        $build.Environment.CARGO_TARGET_DIR | Should -BeExactly (Join-Path $fixture.Repository 'target')

        $child = $fixture.Calls[-1]
        $child.Command | Should -BeExactly $fixture.Binary
        $child.Directory | Should -BeExactly $fixture.Repository
        $child.Environment.Count | Should -Be 1
        $child.Environment.HARVESTER_MORNING_COMMIT | Should -BeExactly $fixture.Commit
        $expected = @(
            '--use-stored-keys'
            '--output-dir', (Join-Path $fixture.Repository 'output')
            '--sources', (Join-Path $fixture.Repository 'output\.sources.ron')
            '--contexts-dir', (Join-Path $fixture.Repository 'contexts')
            '--prompts-dir', (Join-Path $fixture.Repository 'prompts')
            '--archive-out', $expectedTarget.Replace('<target>', $fixture.Target)
        )
        ($child.Arguments -join '|') | Should -BeExactly ($expected -join '|')
        $code | Should -Be $childCode
        $output.Count | Should -Be 2
        $output[0] | Should -BeExactly 'child output'
        $output[1] | Should -BeExactly $fixture.ChildResult
    }
}

Describe 'Harvester morning folder check against real git' {
    BeforeEach {
        Mock -ModuleName HarvesterLaunch Set-HarvesterLaunchUtf8ProcessEncoding {}
        $repository = Join-Path $TestDrive ([guid]::NewGuid().ToString())
        New-Item -ItemType Directory -Path $repository | Out-Null
        # TestDrive can be a short path, while git reports the long one.
        $repository = (& { git init -q -b main $repository; git -C $repository rev-parse --show-toplevel }) -replace '/', '\'
        git -C $repository config user.name test
        git -C $repository config user.email test@example.invalid
        git -C $repository config commit.gpgsign false
        git -C $repository config core.autocrlf false
        # The launcher must see untracked files even when config hides them.
        git -C $repository config status.showUntrackedFiles no
        foreach ($path in 'code.rs', 'README.md', 'docs/a.md', 'contexts/c.toml', 'crates/x/README.md') {
            New-Item -ItemType File -Path (Join-Path $repository $path) -Value $path -Force | Out-Null
        }
        git -C $repository add -A
        git -C $repository commit -q -m base
        $built = [System.Collections.Generic.List[string]]::new()
        $runner = {
            param($Command, $ArgumentList, $WorkingDirectory, $ExitCode, $Environment)
            if ($Command -cne 'git') { $built.Add($Command); $ExitCode.Value = 101; return }
            Push-Location -LiteralPath $WorkingDirectory
            try { & git @ArgumentList 2>$null; $ExitCode.Value = $LASTEXITCODE } finally { Pop-Location }
        }.GetNewClosure()
        $code = -1
    }

    It '<result> with <name>' -ForEach @(
        @{ name = 'a clean folder'; change = {}; result = 'builds' }
        @{ name = 'edited and new docs'; change = { 'x' > README.md; 'x' > docs/a.md; 'x' > docs/new.txt; 'x' > NOTES.md }; result = 'builds' }
        @{ name = 'edited code'; change = { 'x' > code.rs }; result = 'uncommitted_code' }
        @{ name = 'staged code'; change = { 'x' > code.rs; git add code.rs }; result = 'uncommitted_code' }
        @{ name = 'a new untracked file'; change = { 'x' > new.rs }; result = 'uncommitted_code' }
        @{ name = 'an edited context'; change = { 'x' > contexts/c.toml }; result = 'uncommitted_code' }
        @{ name = 'Markdown inside a crate'; change = { 'x' > crates/x/README.md }; result = 'uncommitted_code' }
        @{ name = 'code moved into docs'; change = { git mv code.rs docs/code.rs }; result = 'uncommitted_code' }
        @{ name = 'another branch'; change = { git switch -q -c other }; result = 'not_on_main' }
        @{ name = 'a detached HEAD'; change = { git switch -q --detach }; result = 'not_on_main' }
    ) {
        Push-Location -LiteralPath $repository
        try { & $change } finally { Pop-Location }
        $output = @(Invoke-HarvesterMorningLaunch -RepositoryRoot $repository -ProcessRunner $runner -EnvironmentVariableProbe {} `
                -ArgumentList @('--archive-out', 'C:\archive.md') -ExitCode ([ref]$code) 6>$null)

        $reason = ($output[-1].Substring('HARVESTER_RESULT '.Length) | ConvertFrom-Json).reason
        if ($result -ceq 'builds') {
            $built | Should -Be @('cargo')
            $reason | Should -BeExactly 'cargo_failed'
        } else {
            $built.Count | Should -Be 0
            $reason | Should -BeExactly $result
        }
    }
}

Describe 'Harvester batch script dispatch' {
    It 'routes supplied arguments to the morning policy and keeps the Phase 3 launch for no arguments' {
        $path = Join-Path $PSScriptRoot '..\Start-HarvesterBatch.ps1'
        $tokens = $null
        $errors = $null
        $ast = [System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$tokens, [ref]$errors)

        $errors | Should -BeNullOrEmpty
        $statements = $ast.EndBlock.Statements
        $route = $statements[-2]
        $route | Should -BeOfType ([System.Management.Automation.Language.IfStatementAst])
        $route.Clauses[0].Item1.Extent.Text | Should -BeExactly '$args.Count -gt 0'
        $route.Clauses[0].Item2.Statements[0].Extent.Text |
            Should -BeExactly 'Invoke-HarvesterMorningLaunch -RepositoryRoot $root -ArgumentList $args -ExitCode ([ref]$code)'
        ($route.ElseClause.Statements.Extent.Text -join '|') |
            Should -BeExactly '$spec = Get-HarvesterLaunchSpec -Name Batch -RepositoryRoot $root|Invoke-HarvesterLaunch -Spec $spec -ExitCode ([ref]$code)'
        $statements[-1].Extent.Text | Should -BeExactly 'exit $code'
    }
}
