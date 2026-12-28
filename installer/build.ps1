# Run with PowerShell on Windows x64. WiX tools are local to target/.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    cargo build --locked --release --bin gsk-studio
    if ($LASTEXITCODE) { throw 'Cargo build failed' }
    $version = (Get-Item target/release/gsk-studio.exe).VersionInfo.ProductVersion
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric MSI version' }
    $dir = (New-Item -ItemType Directory -Force target/installer).FullName
    $archive = Join-Path $dir 'wix.zip'
    $hash = '15D50463C73DCE31FBEA5440AC33AF47E92D54D4188166D207E9E39577B8FE0F'
    if (!(Test-Path $archive)) {
        Invoke-WebRequest 'https://api.nuget.org/v3-flatcontainer/wix/3.14.1/wix.3.14.1.nupkg' -OutFile $archive -UseBasicParsing
    }
    if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $hash) { throw 'Unexpected WiX package hash' }
    Expand-Archive -LiteralPath $archive -DestinationPath "$dir/wix" -Force
    $tools = "$dir/wix/tools"
    Add-Type -AssemblyName System.Drawing
    $ico = Get-ChildItem target/release/build/gsk-studio-*/out/studio.ico | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    Copy-Item -LiteralPath $ico.FullName -Destination "$dir/studio.ico" -Force
    foreach ($banner in @($false, $true)) {
        if ($banner) { $height=58; $name='banner'; $size=40; $x=439; $y=9 }
        else { $height=312; $name='dialog'; $size=96; $x=34; $y=108 }
        $bmp = [Drawing.Bitmap]::new(493,$height,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
        $g = [Drawing.Graphics]::FromImage($bmp)
        $icon = [Drawing.Icon]::new($ico.FullName,$size,$size)
        $brush = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(21,27,49))
        try {
            $g.Clear([Drawing.Color]::White)
            if (!$banner) { $g.FillRectangle($brush,0,0,164,$height) }
            $g.DrawIcon($icon,$x,$y)
            $bmp.Save("$dir/$name.bmp",[Drawing.Imaging.ImageFormat]::Bmp)
        } finally { $g.Dispose(); $bmp.Dispose(); $icon.Dispose(); $brush.Dispose() }
    }
    $output = "$dir/GskStudio-$version-x64.msi"
    & "$tools/candle.exe" -nologo -arch x64 "-dVersion=$version" -out "$dir/Studio.wixobj" installer/Studio.wxs
    if ($LASTEXITCODE) { throw 'WiX compile failed' }
    & "$tools/light.exe" -nologo -ext "$tools/WixUIExtension.dll" -cultures:ru-ru -out $output "$dir/Studio.wixobj"
    if ($LASTEXITCODE) { throw 'WiX link failed' }
    Get-Item $output | Select-Object FullName,Length
} finally { Pop-Location }
