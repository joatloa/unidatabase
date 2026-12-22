$ErrorActionPreference = "Stop"

# --- Configuration -----------------------------------------------------------

$DockerDesktopPath = Join-Path $env:ProgramFiles "Docker\Docker\Docker Desktop.exe"
$DockerTimeoutSec  = 300
$ServiceTimeoutSec = 120
$Services          = @("mysql", "postgres")

$PostgresUrl = "postgres://postgres:1234@localhost:15432/unidatabase_test"
$MysqlUrl    = "mysql://root:1234@localhost:13306/unidatabase_test"

# --- Helpers -----------------------------------------------------------------

function Write-Step([string]$Message) {
    Write-Host "`n$Message" -ForegroundColor Yellow
}

function Write-Ok([string]$Message) {
    Write-Host "  [ok] $Message" -ForegroundColor Green
}

function Write-Fail([string]$Message) {
    Write-Host "  [!!] $Message" -ForegroundColor Red
}

function Invoke-Quiet {
    param([scriptblock]$Command)

    $previous = $ErrorActionPreference
    $ErrorActionPreference = "Continue"

    try {
        $output = & $Command 2>&1
        if ($LASTEXITCODE -eq 0) {
            return ($output | Out-String).Trim()
        }
        return $null
    }
    finally {
        $ErrorActionPreference = $previous
    }
}

function Test-DockerEngine {
    $null -ne (Invoke-Quiet { docker info })
}

function Wait-DockerEngine {
    if (Test-DockerEngine) {
        return
    }

    Write-Step "Docker engine unavailable, starting Docker Desktop..."

    if (-not (Test-Path $DockerDesktopPath)) {
        throw "Docker Desktop not found at '$DockerDesktopPath'. Start it manually."
    }

    Start-Process $DockerDesktopPath

    $timer = [Diagnostics.Stopwatch]::StartNew()

    while (-not (Test-DockerEngine)) {
        if ($timer.Elapsed.TotalSeconds -ge $DockerTimeoutSec) {
            throw "Docker engine not ready after $DockerTimeoutSec s."
        }

        Write-Host (
            "  waiting... {0}/{1}s" -f
            [int]$timer.Elapsed.TotalSeconds,
            $DockerTimeoutSec
        ) -ForegroundColor DarkGray

        Start-Sleep -Seconds 5
    }
}

function Wait-ServiceHealthy([string]$Service) {
    $container = "unidatabase-$Service"
    $timer = [Diagnostics.Stopwatch]::StartNew()

    while ($true) {
        $status = Invoke-Quiet {
            docker inspect --format "{{.State.Health.Status}}" $container
        }

        if ($status -eq "healthy") {
            return
        }

        if ($timer.Elapsed.TotalSeconds -ge $ServiceTimeoutSec) {
            docker compose logs --tail 50 $Service
            throw "$Service did not become healthy within $ServiceTimeoutSec s."
        }

        Start-Sleep -Seconds 2
    }
}

function Invoke-Benchmark {
    param(
        [string]$Name,
        [string]$Features
    )

    Write-Step "Running $Name benchmarks..."

    cargo bench --bench $Name --features $Features

    if ($LASTEXITCODE -ne 0) {
        Write-Fail "$Name benchmarks failed (exit code $LASTEXITCODE)."
        throw "Benchmark suite '$Name' failed."
    }

    Write-Ok "$Name benchmarks completed."
}

# --- Main --------------------------------------------------------------------

Write-Host "=== Unidatabase benchmarks ===" -ForegroundColor Cyan

$benchExitCode = 0
$dockerStarted = $false

try {
    if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
        throw "Docker is not installed or not in PATH."
    }

    # --- Docker --------------------------------------------------------------

    Write-Step "Checking Docker..."
    Wait-DockerEngine
    Write-Ok "Docker engine is ready"

    Write-Step "Starting server databases..."
    docker compose up -d

    if ($LASTEXITCODE -ne 0) {
        docker compose ps
        docker compose logs --tail 50
        throw "Failed to start Docker services."
    }

    $dockerStarted = $true
    Write-Ok "Containers started"

    Write-Step "Waiting for databases to become healthy..."

    foreach ($service in $Services) {
        Wait-ServiceHealthy $service
        Write-Ok "$service is healthy"
    }

    # --- Environment ---------------------------------------------------------

    $env:POSTGRES_URL = $PostgresUrl
    $env:MYSQL_URL    = $MysqlUrl

    # --- SQLite --------------------------------------------------------------

    Invoke-Benchmark `
        -Name "sqlite" `
        -Features "sqlx-sqlite,diesel-sqlite"

    # --- PostgreSQL ----------------------------------------------------------

    Invoke-Benchmark `
        -Name "postgres" `
        -Features "sqlx-postgres,diesel-postgres"

    # --- MySQL ---------------------------------------------------------------

    Invoke-Benchmark `
        -Name "mysql" `
        -Features "sqlx-mysql,diesel-mysql"

    Write-Host "`n=== All benchmarks completed successfully ===" -ForegroundColor Green
}
catch {
    Write-Fail $_
    $benchExitCode = 1
}
finally {
    if ($dockerStarted) {
        Write-Step "Stopping databases..."

        docker compose down

        if ($LASTEXITCODE -eq 0) {
            Write-Ok "Containers stopped"
        }
        else {
            Write-Fail "Failed to stop containers"
            if ($benchExitCode -eq 0) {
                $benchExitCode = $LASTEXITCODE
            }
        }
    }
}

exit $benchExitCode
