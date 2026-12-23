<#
.SYNOPSIS
Builds the signed x64 test drivers and packages the VM inputs below target-hw.
.DESCRIPTION
Uses existing MSVC tools, portable WDK/SDK files from NuGet and OpenSSL from Git for Windows.
SimBatt and Simple Audio Sample are from Microsoft's Windows-driver-samples (MS-PL).
The WDK and SDK have their own licenses in the downloaded packages.
#>
[CmdletBinding()]
param([string]$OpenSsl = "$env:ProgramFiles\Git\usr\bin\openssl.exe")

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../target-hw'))
$samplesCommit = 'bc620750290b6bd463a8168ade5e54255ab9cac7'
$kitsVersion = '10.0.26100.4204'
$kit = '10.0.26100.0'
$kmdf = '1.31' # In-box on Windows 10 2004 and later.

function Invoke-Tool {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path -Leaf $Program) exited with $LASTEXITCODE" }
}
function Get-Archive {
    param([string]$Url, [string]$Name, [string]$Directory, [string[]]$Entries = @())
    $archive = Join-Path $root $Name
    if (-not (Test-Path -LiteralPath $archive)) {
        Invoke-Tool curl.exe @('--fail', '--silent', '--show-error', '--location', '--retry', '2', '--max-time', '600', '-o', "$archive.partial", $Url)
        Move-Item -LiteralPath "$archive.partial" -Destination $archive
    }
    $null = New-Item -ItemType Directory -Path $Directory -Force
    $marker = Join-Path $Directory "$Name.extracted"
    if (-not (Test-Path -LiteralPath $marker)) {
        Invoke-Tool tar.exe (@('-xf', $archive, '-C', $Directory) + $Entries)
        $null = New-Item -ItemType File -Path $marker
    }
}
function Get-Kit {
    param([string]$Package, [string]$Archive, [string]$Directory)
    Get-Archive "https://api.nuget.org/v3-flatcontainer/$Package/$kitsVersion/$Package.$kitsVersion.nupkg" $Archive $Directory
}

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$cl = @(Invoke-Tool $vswhere @('-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
        '-find', 'VC\Tools\MSVC\**\bin\Hostx64\x64\cl.exe') | Sort-Object -Descending)[0]
if (-not $cl) { throw 'The x64 MSVC build tools are missing' }
if (-not (Test-Path -LiteralPath $OpenSsl)) { throw "OpenSSL was not found at $OpenSsl" }
$link = Join-Path (Split-Path -Parent $cl) 'link.exe'
$wdk = Join-Path $root 'wdk'
$sdk = Join-Path $root 'microsoft.windows.sdk.cpp'
$samples = "Windows-driver-samples-$samplesCommit"
Get-Archive "https://codeload.github.com/microsoft/Windows-driver-samples/zip/$samplesCommit" 'samples.zip' $root @("$samples/simbatt", "$samples/audio/simpleaudiosample", "$samples/LICENSE")
Get-Kit 'microsoft.windows.wdk.x64' 'wdk.nupkg' $wdk
Get-Kit 'microsoft.windows.sdk.cpp' 'microsoft.windows.sdk.cpp.nupkg' $sdk
$samples = Join-Path $root $samples
$wdk = Join-Path $wdk 'c'
$sdk = Join-Path $sdk 'c'
$signTool = Join-Path $sdk "bin\$kit\x64\signtool.exe"
$stampInf = Join-Path $wdk "bin\$kit\x64\stampinf.exe"
$inf2cat = Join-Path $wdk "bin\$kit\x86\Inf2Cat.exe"
$driverLib = Join-Path $wdk "Lib\$kit\km\x64"
$frameworkLib = Join-Path $wdk "Lib\wdf\kmdf\x64\$kmdf"
$msvcInclude = (Resolve-Path -LiteralPath (Join-Path (Split-Path -Parent $cl) '../../../include')).Path
$work = (New-Item -ItemType Directory -Path (Join-Path $root ('build-' + [Guid]::NewGuid().ToString('N'))) -Force).FullName
$package = (New-Item -ItemType Directory -Path (Join-Path $work 'package')).FullName
$baseFlags = @('/nologo', '/c', '/kernel', '/O2', '/GS', '/Gy', '/Zl', '/Zp8', '/GR-', '/wd4986',
    '/D_AMD64_', '/DAMD64', '/D_WIN64', '/DWINVER=0x0A00', '/D_WIN32_WINNT=0x0A00',
    '/DNTDDI_VERSION=0x0A000008', '/DUNICODE', '/D_UNICODE', '/DPOOL_NX_OPTIN=1',
    # Without these the driver asks for KMDF version 0xFFFFFFFF and its entry point fails.
    "/DKMDF_VERSION_MAJOR=$($kmdf.Split('.')[0])", "/DKMDF_VERSION_MINOR=$($kmdf.Split('.')[1])",
    "/I$wdk\Include\$kit\km", "/I$wdk\Include\$kit\km\crt", "/I$msvcInclude",
    "/I$sdk\Include\$kit\shared", "/I$sdk\Include\$kit\ucrt", "/I$wdk\Include\wdf\kmdf\$kmdf")

function Build-Driver {
    param([string]$Name, [string[]]$Sources, [string[]]$Flags, [string[]]$Libraries, [string]$Inf)
    $dir = (New-Item -ItemType Directory -Path (Join-Path $package $Name)).FullName
    Push-Location -LiteralPath $work
    try {
        Invoke-Tool $cl ($baseFlags + $Flags + $Sources)
        $objects = $Sources | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) + '.obj' }
        Invoke-Tool $link (@('/NOLOGO', '/DRIVER', '/SUBSYSTEM:NATIVE,10.00', '/OSVERSION:10.00',
            '/NODEFAULTLIB', '/MANIFEST:NO', '/INTEGRITYCHECK', '/ENTRY:FxDriverEntry', "/OUT:$dir\$Name.sys",
            "/LIBPATH:$driverLib", "/LIBPATH:$frameworkLib", 'ntoskrnl.lib', 'hal.lib', 'wmilib.lib',
            'bufferoverflowfastfailk.lib', 'wdfldr.lib', 'wdfdriverentry.lib') + $Libraries + $objects)
    } finally { Pop-Location }
    $Inf | Set-Content -LiteralPath "$dir\$Name.inf" -Encoding ascii
    Invoke-Tool $stampInf @('-f', "$dir\$Name.inf", '-a', 'amd64', '-k', $kmdf, '-d', '07/01/2025', '-v', '1.0.0.0')
}
$battery = Join-Path $samples 'simbatt\func'
$inf = (Get-Content -LiteralPath "$battery\simbatt.inx" -Raw).
    Replace('{6B34C467-CE1F-4c0d-A3E4-F98A5718A9D6}\SimBatt', 'Root\LivelySimBatt').
    Replace('TODO-Set-Provider', 'Lively VM Test').
    Replace('TODO-Set-Manufacturer', 'Lively VM Test')
$inf += @'

[SimBatt_Device.NT.Wdf]
KmdfService = simbatt, SimBatt_Wdf
[SimBatt_Wdf]
KmdfLibraryVersion = $KMDFVERSION$
'@
Build-Driver 'simbatt' @("$battery\miniclass.c", "$battery\wdf.c") @() @('battc.lib') $inf

$audio = Join-Path $samples 'audio\simpleaudiosample\Source'
# The sample uses APIs present from Windows 10 2004. Its INF starts at Windows 11.
$inf = (Get-Content -LiteralPath "$audio\Main\SimpleAudioSample.inx" -Raw).
    Replace('...22000', '...19041').
    Replace('TODO-Set-Provider', 'Lively VM Test').
    Replace('TODO-Set-Manufacturer', 'Lively VM Test')
$sources = foreach ($part in 'Main', 'Filters', 'Utilities') {
    [xml]$project = Get-Content -LiteralPath "$audio\$part\$part.vcxproj"
    foreach ($item in $project.Project.ItemGroup.ClCompile | Where-Object { $_ -and $_.Include }) {
        Join-Path "$audio\$part" $item.Include
    }
}
Build-Driver 'SimpleAudioSample' $sources @("/I$audio", "/I$audio\Inc", "/I$audio\Main", "/I$audio\Filters",
    "/I$audio\Utilities", '/D_USE_WAVERT_', '/D_USE_IPortClsRuntimePower', '/D_NEW_DELETE_OPERATORS_',
    '/DPC_IMPLEMENTATION') @('portcls.lib', 'stdunk.lib', 'libcntpr.lib') $inf

# Windows refuses a signature by a certificate that is its own authority, so there are two.
# Keep the keys in files. Sign the SYS before making the catalog that covers it.
$authority = Join-Path $package 'lively-vm-authority.cer'
$authorityPem = Join-Path $work 'authority.pem'
$authorityKey = Join-Path $work 'authority-private.pem'
$request = Join-Path $work 'request.pem'
$extensions = Join-Path $work 'extensions.txt'
$cert = Join-Path $package 'lively-vm-hardware.cer'
$pem = Join-Path $work 'certificate.pem'
$key = Join-Path $work 'private.pem'
$pfx = Join-Path $work 'signing.pfx'
$pass = [Guid]::NewGuid().ToString('N')
try {
    Invoke-Tool $OpenSsl @('req', '-x509', '-newkey', 'rsa:2048', '-sha256', '-nodes', '-days', '365',
        '-subj', '/CN=Lively VM Hardware Authority', '-addext', 'keyUsage=critical,keyCertSign',
        '-keyout', $authorityKey, '-out', $authorityPem)
    Invoke-Tool $OpenSsl @('x509', '-in', $authorityPem, '-outform', 'DER', '-out', $authority)
    Invoke-Tool $OpenSsl @('req', '-new', '-newkey', 'rsa:2048', '-sha256', '-nodes',
        '-subj', '/CN=Lively VM Hardware Test', '-keyout', $key, '-out', $request)
    'basicConstraints=critical,CA:FALSE', 'keyUsage=critical,digitalSignature', 'extendedKeyUsage=codeSigning' |
        Set-Content -LiteralPath $extensions -Encoding ascii
    Invoke-Tool $OpenSsl @('x509', '-req', '-in', $request, '-CA', $authorityPem, '-CAkey', $authorityKey, '-CAcreateserial',
        '-sha256', '-days', '365', '-extfile', $extensions, '-out', $pem)
    Invoke-Tool $OpenSsl @('x509', '-in', $pem, '-outform', 'DER', '-out', $cert)
    Invoke-Tool $OpenSsl @('pkcs12', '-export', '-in', $pem, '-inkey', $key, '-out', $pfx, '-passout', "pass:$pass")
    $thumbprint = ([Security.Cryptography.X509Certificates.X509Certificate2]::new($cert)).Thumbprint
    # CERT_E_UNTRUSTEDROOT and CERT_E_CHAINING
    $untrusted = -2146762487, -2146762486 | ForEach-Object { [ComponentModel.Win32Exception]::new($_).Message }
    Add-Type -AssemblyName System.Security.Cryptography.Pkcs
    foreach ($name in 'simbatt', 'SimpleAudioSample') {
        $dir = Join-Path $package $name
        $driver = Join-Path $dir "$name.sys"
        $catalog = Join-Path $dir "$name.cat"
        Invoke-Tool $signTool @('sign', '/fd', 'SHA256', '/f', $pfx, '/p', $pass, '/ac', $authority, $driver)
        Invoke-Tool $inf2cat @("/driver:$dir", '/os:10_VB_X64')
        Invoke-Tool $signTool @('sign', '/fd', 'SHA256', '/f', $pfx, '/p', $pass, '/ac', $authority, $catalog)
        $cms = [Security.Cryptography.Pkcs.SignedCms]::new()
        $cms.Decode([IO.File]::ReadAllBytes($catalog))
        $cms.CheckSignature($true)
        foreach ($file in $driver, $catalog) {
            $sig = Get-AuthenticodeSignature -LiteralPath $file
            # The test root is deliberately absent from the host trust store.
            if (($sig.Status -ne 'Valid' -and $sig.StatusMessage -notin $untrusted) -or
                -not $sig.SignerCertificate -or $sig.SignerCertificate.Thumbprint -ne $thumbprint) {
                throw "Signature verification failed for ${file}: $($sig.StatusMessage)"
            }
            Write-Host "$(Split-Path -Leaf $file) signed by $thumbprint ($($sig.Status))"
        }
    }
} finally {
    Remove-Item -LiteralPath $key, $authorityKey, $pfx -ErrorAction SilentlyContinue
}
Copy-Item -LiteralPath (Join-Path $wdk "tools\$kit\x64\devcon.exe") -Destination $package
Copy-Item -LiteralPath "$samples\LICENSE" -Destination "$package\Windows-driver-samples-MS-PL.txt"
$zip = Join-Path $root 'virtual-hardware.zip'
Compress-Archive -Path "$package\*" -DestinationPath $zip -Force
Get-Item -LiteralPath $zip
