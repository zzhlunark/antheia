# 安装 + 关联 .md —— 把「双击 .md」指向本程序
#
# .md 文件图标由安装目录中的 markdown-doc.ico 单独提供。
#
# ## Windows 的限制（诚实版）
#
# 「默认应用」由 UserChoice 哈希保护，任何脚本都不能改写它（防劫持）。
# 但本机常见形态是：UserChoice 的 ProgId = `Applications\antheia.exe`
# （当初在「打开方式」里按文件名关联时 Windows 记下的）。这种形态下
# **改这个 ProgID 的打开命令就等于换了默认应用** —— 不碰 UserChoice，
# 双击立即指向新 exe。脚本会更新本应用的各个 ProgID，并刷新文档图标。
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts/associate-md.ps1
#   powershell ... -Exe "D:\某处\antheia.exe"   # 不装到稳定目录，直接关联该路径
#
# 卸载：删 HKCU:\Software\Classes\Applications\antheia.exe 与
# HKCU:\Software\Classes\Antheia.MD、Antheia.Markdown，再删安装目录。

param(
    # 空 = 用本项目 target/release 的产物并复制到稳定目录
    [string]$Exe = ""
)

$ErrorActionPreference = "Stop"
$classes = "HKCU:\Software\Classes"

# ── 1. 定位 exe 和文档图标───────────────────────────────────
$docIconSource = Join-Path $PSScriptRoot "installer/assets/markdown-doc.ico"
if (-not $Exe) {
    $built = Join-Path $PSScriptRoot "..\target\release\antheia.exe"
    if (-not (Test-Path $built)) {
        Write-Host "找不到构建产物：$built" -ForegroundColor Red
        Write-Host "先 cargo build -p antheia-app --release，或用 -Exe 指定。"
        exit 1
    }
    $installDir = Join-Path $env:LOCALAPPDATA "Programs\Antheia"
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    $Exe = Join-Path $installDir "antheia.exe"
    Copy-Item $built $Exe -Force
    Copy-Item -LiteralPath $docIconSource -Destination (Join-Path $installDir "markdown-doc.ico") -Force
    Write-Host "已安装到稳定目录：$Exe" -ForegroundColor Green
}
else {
    $Exe = [System.IO.Path]::GetFullPath($Exe)
    if (-not (Test-Path $Exe)) { Write-Host "找不到 $Exe" -ForegroundColor Red; exit 1 }
    $docIcon = Join-Path (Split-Path $Exe -Parent) "markdown-doc.ico"
    if ([System.IO.Path]::GetFullPath($docIconSource) -ne $docIcon) {
        Copy-Item -LiteralPath $docIconSource -Destination $docIcon -Force
    }
}

# ── 2. 探测现有 UserChoice，优先改写 Applications 形态 ───────
$choice = Get-ItemProperty `
    "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.md\UserChoice" `
    -ErrorAction SilentlyContinue
$progIdOfChoice = $choice.ProgId

# ── 3. 同步应用入口与当前、旧版命名 ProgID ───────────────────
$progIds = @("Applications\antheia.exe", "Applications\antheia-md.exe", "Antheia.MD", "Antheia.Markdown")
$docIcon = Join-Path (Split-Path $Exe -Parent) "markdown-doc.ico"
foreach ($progId in $progIds) {
    $root = New-Item -Path "$classes\$progId" -Force
    New-ItemProperty -Path $root.PSPath -Name "(Default)" -Value "Antheia Markdown 文档" -PropertyType String -Force | Out-Null
    $command = New-Item -Path "$classes\$progId\shell\open\command" -Force
    $openCommand = '"{0}" "%1"' -f $Exe
    New-ItemProperty -Path $command.PSPath -Name "(Default)" -Value $openCommand -PropertyType String -Force | Out-Null
    $icon = New-Item -Path "$classes\$progId\DefaultIcon" -Force
    New-ItemProperty -Path $icon.PSPath -Name "(Default)" -Value "$docIcon,0" -PropertyType String -Force | Out-Null
}
foreach ($application in @("Applications\antheia.exe", "Applications\antheia-md.exe")) {
    New-ItemProperty -Path "$classes\$application" -Name "FriendlyAppName" -Value "Antheia" -PropertyType String -Force | Out-Null
    $supported = New-Item -Path "$classes\$application\SupportedTypes" -Force
    New-ItemProperty -Path $supported.PSPath -Name ".md" -Value "" -PropertyType String -Force | Out-Null
}
$owl = "$classes\.md\OpenWithProgids"
New-Item -Path $owl -Force | Out-Null
foreach ($progId in @("Antheia.MD", "Antheia.Markdown")) {
    New-ItemProperty -Path $owl -Name $progId -Value ([byte[]]@()) -PropertyType None -Force | Out-Null
}

if (-not ("AntheiaAssociationNotify" -as [type])) {
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AntheiaAssociationNotify {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(uint eventId, uint flags, IntPtr first, IntPtr second);
}
'@
}
[AntheiaAssociationNotify]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)

if ($progIdOfChoice -in $progIds) {
    Write-Host "已更新 .md 默认应用入口：$Exe" -ForegroundColor Green
    Write-Host "已刷新文档图标：$docIcon"
} else {
    Write-Host ""
    Write-Host "注册完成。当前 .md 的默认应用是：$progIdOfChoice" -ForegroundColor Yellow
    if (-not $progIdOfChoice) { Write-Host "（尚未设置默认）" }
    Write-Host "设为默认需一次手动点击（UserChoice 哈希保护，脚本不能代做）：" -ForegroundColor Yellow
    Write-Host "  右键任意 .md → 打开方式 → 选择其他应用 → Antheia → 勾「始终」。"
}
