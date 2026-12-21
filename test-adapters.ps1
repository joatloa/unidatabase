$ErrorActionPreference = "Stop"

# --- Configuration -----------------------------------------------------------

$DockerDesktopPath = Join-Path $env:ProgramFiles "Docker\Docker\Docker Desktop.exe"
$DockerTimeoutSec  = 300
$ServiceTimeoutSec = 120
$Services          = @("mysql", "postgres")
$CargoFeatures     = "sqlx-postgres sqlx-mysql diesel-postgres diesel-mysql"

$PostgresUrl = "postgres://postgres:1234@localhost:15432/unidatabase_test"
$MysqlUrl    = "mysql://root:1234@localhost:13306/unidatabase_test"

# --- Helpers -----------------------------------------------------------------

function Write-Step([string]$Message) { Write-Host "`n$Message" -ForegroundColor Yellow }
function Write-Ok([string]$Message)   { Write-Host "  [ok] $Message" -ForegroundColor Green }
function Write-Fail([string]$Message) { Write-Host "  [!!] $Message" -ForegroundColor Red }

# Runs a native command quietly and returns its stdout (or $null on failure).
# Native stderr must not trigger a terminating error, so it is relaxed locally.
function Invoke-Quiet {
    param([scriptblock]$Command)

    $previous = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $output = & $Command 2>&1
        if ($LASTEXITCODE -eq 0) { return ($output | Out-String).Trim() }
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
    if (Test-DockerEngine) { return }

    Write-Step "Docker engine unavailable, starting Docker Desktop..."

    if (-not (Test-Path $DockerDesktopPath)) {
        throw "Docker Desktop not found at '$DockerDesktopPath'. Start it manually."
    }
    Start-Process $DockerDesktopPath

    $timer = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-DockerEngine)) {
        if ($timer.Elapsed.TotalSeconds -ge $DockerTimeoutSec) {
            throw "Docker engine not ready after $DockerTimeoutSec s. Start Docker Desktop manually."
        }
        Write-Host ("  waiting... {0}/{1}s" -f [int]$timer.Elapsed.TotalSeconds, $DockerTimeoutSec) -ForegroundColor DarkGray
        Start-Sleep -Seconds 5
    }
}

function Wait-ServiceHealthy([string]$Service) {
    $container = "unidatabase-$Service"
    $timer = [Diagnostics.Stopwatch]::StartNew()

    while ($true) {
        $status = Invoke-Quiet { docker inspect --format "{{.State.Health.Status}}" $container }
        if ($status -eq "healthy") { return }

        if ($timer.Elapsed.TotalSeconds -ge $ServiceTimeoutSec) {
            docker compose logs --tail 50 $Service
            throw "$Service did not become healthy within $ServiceTimeoutSec s."
        }
        Start-Sleep -Seconds 2
    }
}

# --- Main --------------------------------------------------------------------

Write-Host "=== Unidatabase server adapter tests ===" -ForegroundColor Cyan

if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
    throw "Docker is not installed or not in PATH."
}

Write-Step "Checking Docker..."
Wait-DockerEngine
Write-Ok "Docker engine is ready"

Write-Step "Starting databases..."
docker compose up -d
if ($LASTEXITCODE -ne 0) {
    Write-Fail "docker compose failed"
    docker compose ps
    docker compose logs --tail 50
    throw "Failed to start Docker services. See the output above."
}
Write-Ok "Containers started"

Write-Step "Waiting for databases to become healthy..."
foreach ($service in $Services) {
    Wait-ServiceHealthy $service
    Write-Ok "$service is healthy"
}

$env:SQLX_POSTGRES_URL  = $PostgresUrl
$env:SQLX_MYSQL_URL     = $MysqlUrl
$env:DIESEL_POSTGRES_URL = $PostgresUrl
$env:DIESEL_MYSQL_URL    = $MysqlUrl

try {
    Write-Step "Running cargo tests..."
    cargo test --features $CargoFeatures
    $testExitCode = $LASTEXITCODE

    if ($testExitCode -eq 0) {
        Write-Ok "All server adapter tests passed."
    } else {
        Write-Fail "Some server adapter tests failed (exit code $testExitCode)."
    }
}
finally {
    Write-Step "Stopping databases..."
    docker compose down

    if ($LASTEXITCODE -eq 0) {
        Write-Ok "Containers stopped"
    } else {
        Write-Fail "Failed to stop containers"
    }
}

exit $testExitCode
