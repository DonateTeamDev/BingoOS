
$ErrorActionPreference = "Stop"

$path = Join-Path $PSScriptRoot "build\bingo.img"

if (!(Test-Path $path)) {
    throw "Disk image not found."
}

$stream = $null

try {
    $stream = [System.IO.File]::Open(
        $path,
        [System.IO.FileMode]::Open,
        [System.IO.FileAccess]::ReadWrite,
        [System.IO.FileShare]::None
    )

    $diskSize = $stream.Length
    $sectorSize = 512
    $totalDiskSectors = [int]($diskSize / $sectorSize)

    if (($diskSize % $sectorSize) -ne 0 -or $diskSize -lt 64MB) {
        throw "Disk image must be at least 64 MiB and sector aligned."
    }

    $partitionStart = 2048

    # FAT12 geometry
    $reserved = 1
    $fatCount = 2
    $sectorsPerCluster = 1
    $rootEntries = 224
    $rootDirSectors = [int][Math]::Ceiling(($rootEntries * 32) / 512)

    # FAT12 maximum cluster count
    $maxClusters = 4084

    $fatSize = 12

    while ($true) {
        $partitionSize = $reserved +
            ($fatCount * $fatSize) +
            $rootDirSectors +
            $maxClusters

        $clusters = $maxClusters

        $newFatSize = [int][Math]::Ceiling(
            (($clusters + 2) * 3 / 2) / 512
        )

        if ($newFatSize -eq $fatSize) {
            break
        }

        $fatSize = $newFatSize
    }

    if (($partitionStart + $partitionSize) -gt $totalDiskSectors) {
        throw "Disk image is too small for this partition."
    }

    $firstFatSector = $partitionStart + $reserved
    $rootDirStart = $firstFatSector + ($fatCount * $fatSize)
    $firstDataSector = $rootDirStart + $rootDirSectors

    Write-Host "Disk sectors: $totalDiskSectors"
    Write-Host "Partition start: $partitionStart"
    Write-Host "Partition size: $partitionSize"
    Write-Host "FAT size: $fatSize"
    Write-Host "Root directory sectors: $rootDirSectors"
    Write-Host "Cluster count: $clusters"

    function Set-U16($buffer, $offset, $value) {
        $bytes = [BitConverter]::GetBytes([uint16]$value)
        [Array]::Copy($bytes, 0, $buffer, $offset, 2)
    }

    function Set-U32($buffer, $offset, $value) {
        $bytes = [BitConverter]::GetBytes([uint32]$value)
        [Array]::Copy($bytes, 0, $buffer, $offset, 4)
    }

    function Write-Sector($lba, $buffer) {
        $stream.Position = [long]$lba * 512
        $stream.Write($buffer, 0, 512)
    }

    # Clear partition
    Write-Host "Clearing partition..."

    $zeroBuffer = New-Object byte[] (1024 * 1024)
    $stream.Position = [long]$partitionStart * 512

    $remaining = [long]$partitionSize * 512

    while ($remaining -gt 0) {
        $count = [int][Math]::Min($remaining, $zeroBuffer.Length)
        $stream.Write($zeroBuffer, 0, $count)
        $remaining -= $count
    }

    # Create MBR
    Write-Host "Creating MBR..."

    $mbr = New-Object byte[] 512

    $stream.Position = 0
    $null = $stream.Read($mbr, 0, 512)

    $p = 446

    $mbr[$p] = 0
    $mbr[$p + 1] = 0xFE
    $mbr[$p + 2] = 0xFF
    $mbr[$p + 3] = 0xFF

    # FAT12 partition type
    $mbr[$p + 4] = 0x01

    $mbr[$p + 5] = 0xFE
    $mbr[$p + 6] = 0xFF
    $mbr[$p + 7] = 0xFF

    Set-U32 $mbr ($p + 8) $partitionStart
    Set-U32 $mbr ($p + 12) $partitionSize

    $mbr[510] = 0x55
    $mbr[511] = 0xAA

    Write-Sector 0 $mbr

    # Create FAT12 boot sector
    Write-Host "Creating FAT12 boot sector..."

    $boot = New-Object byte[] 512

    $boot[0] = 0xEB
    $boot[1] = 0x3C
    $boot[2] = 0x90

    [Array]::Copy(
        [System.Text.Encoding]::ASCII.GetBytes("BINGOOS "),
        0, $boot, 3, 8
    )

    Set-U16 $boot 11 512

    $boot[13] = $sectorsPerCluster

    Set-U16 $boot 14 $reserved

    $boot[16] = $fatCount

    Set-U16 $boot 17 $rootEntries
    Set-U16 $boot 19 $partitionSize

    $boot[21] = 0xF8

    Set-U16 $boot 22 $fatSize
    Set-U16 $boot 24 32
    Set-U16 $boot 26 64

    Set-U32 $boot 28 $partitionStart
    Set-U32 $boot 32 0

    $boot[36] = 0
    $boot[38] = 0x29

    Set-U32 $boot 39 0xB1000001

    [Array]::Copy(
        [System.Text.Encoding]::ASCII.GetBytes("BINGOOS    "),
        0, $boot, 43, 11
    )

    [Array]::Copy(
        [System.Text.Encoding]::ASCII.GetBytes("FAT12   "),
        0, $boot, 54, 8
    )

    $boot[510] = 0x55
    $boot[511] = 0xAA

    Write-Sector $partitionStart $boot

    # Initialize both FAT copies
    Write-Host "Initializing FAT tables..."

    $fatBuffer = New-Object byte[] 512

    $fatBuffer[0] = 0xF8
    $fatBuffer[1] = 0xFF
    $fatBuffer[2] = 0xFF

    Write-Sector $firstFatSector $fatBuffer
    Write-Sector ($firstFatSector + $fatSize) $fatBuffer

    # Initialize root directory
    Write-Host "Initializing root directory..."

    $rootBuffer = New-Object byte[] 512

    for ($i = 0; $i -lt $rootDirSectors; $i++) {
        Write-Sector ($rootDirStart + $i) $rootBuffer
    }

    $stream.Flush()

    Write-Host ""
    Write-Host "FAT12 formatting successful!"
    Write-Host "Partition start: $partitionStart"
    Write-Host "Partition sectors: $partitionSize"
    Write-Host "Root directory LBA: $rootDirStart"
    Write-Host "First data sector: $firstDataSector"
    Write-Host "Cluster count: $clusters"
}
finally {
    if ($null -ne $stream) {
        $stream.Dispose()
    }
}
