# Captura la ventana de ih-ui en el runner de Windows.
# Falla (exit 1) si no aparece la ventana o si el PNG es de un solo color.
# El workflow marca este paso con continue-on-error: el resto del CI sigue.

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
$png = Join-Path $root 'target\ih-ui-screenshot.png'
$env:IH_UI_SIZE = '1600x900'
New-Item -ItemType Directory -Force -Path (Join-Path $root 'target') | Out-Null

function Note([string]$Message) {
    Write-Host $Message
    if ($env:GITHUB_STEP_SUMMARY) {
        Add-Content -Path $env:GITHUB_STEP_SUMMARY -Value $Message
    }
}

# Add-Type reemplaza las referencias de base. Hay que pasar el runtime, las
# colecciones y Drawing.Common (en PowerShell 7, Bitmap ya no está en System.Drawing).
# List<> y el resto del runtime viven en System.Private.CoreLib. Las fachadas
# (System.Collections, System.Runtime) solo reenvían y el compilador las rechaza.
$refNames = @(
    'System.Private.CoreLib',
    'System.Drawing.Primitives',
    'System.Drawing.Common'
)
$refs = foreach ($name in $refNames) {
    $loaded = [System.Reflection.Assembly]::Load($name)
    if (-not $loaded.Location) {
        throw "$name no tiene archivo para pasarle al compilador."
    }
    $loaded.Location
}
$refs | ForEach-Object { Write-Host "ref $_" }
Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public static class IhShot {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string title);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hwnd, int cmd);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumProc cb, IntPtr lparam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetWindowText(IntPtr hwnd, StringBuilder sb, int max);

    public struct RECT {
        public int Left, Top, Right, Bottom;
    }

    public static string VisibleTitles() {
        var list = new List<string>();
        EnumProc proc = (hwnd, l) => {
            if (!IsWindowVisible(hwnd)) return true;
            var sb = new StringBuilder(512);
            GetWindowText(hwnd, sb, sb.Capacity);
            if (sb.Length > 0) list.Add(sb.ToString());
            return true;
        };
        EnumWindows(proc, IntPtr.Zero);
        GC.KeepAlive(proc);
        return string.Join(" | ", list);
    }

    public static Bitmap FromScreen(IntPtr hwnd) {
        RECT rect;
        if (!GetWindowRect(hwnd, out rect)) {
            throw new InvalidOperationException("GetWindowRect falló");
        }
        int w = rect.Right - rect.Left;
        int h = rect.Bottom - rect.Top;
        if (w <= 0 || h <= 0) {
            throw new InvalidOperationException("la ventana no tiene tamaño");
        }
        var bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp)) {
            g.CopyFromScreen(rect.Left, rect.Top, 0, 0, new Size(w, h));
        }
        return bmp;
    }

    public static Bitmap FromPrint(IntPtr hwnd) {
        RECT rect;
        if (!GetWindowRect(hwnd, out rect)) {
            throw new InvalidOperationException("GetWindowRect falló");
        }
        int w = rect.Right - rect.Left;
        int h = rect.Bottom - rect.Top;
        if (w <= 0 || h <= 0) {
            throw new InvalidOperationException("la ventana no tiene tamaño");
        }
        var bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp)) {
            IntPtr hdc = g.GetHdc();
            bool ok = PrintWindow(hwnd, hdc, 2);
            g.ReleaseHdc(hdc);
            if (!ok) {
                bmp.Dispose();
                throw new InvalidOperationException("PrintWindow falló");
            }
        }
        return bmp;
    }

    public static bool IsUniform(Bitmap bmp, out string color) {
        color = "#000000";
        if (bmp == null || bmp.Width == 0 || bmp.Height == 0) return true;
        var data = bmp.LockBits(
            new Rectangle(0, 0, bmp.Width, bmp.Height),
            ImageLockMode.ReadOnly,
            PixelFormat.Format32bppArgb);
        try {
            int absStride = Math.Abs(data.Stride);
            int bytes = absStride * bmp.Height;
            IntPtr origin = data.Stride >= 0
                ? data.Scan0
                : IntPtr.Add(data.Scan0, (bmp.Height - 1) * data.Stride);
            byte[] buf = new byte[bytes];
            Marshal.Copy(origin, buf, 0, bytes);
            byte b0 = buf[0];
            byte g0 = buf[1];
            byte r0 = buf[2];
            color = string.Format("#{0:X2}{1:X2}{2:X2}", r0, g0, b0);
            for (int y = 0; y < bmp.Height; y++) {
                int row = y * absStride;
                for (int x = 0; x < bmp.Width; x++) {
                    int i = row + x * 4;
                    if (buf[i] != b0 || buf[i + 1] != g0 || buf[i + 2] != r0) return false;
                }
            }
            return true;
        } finally {
            bmp.UnlockBits(data);
        }
    }
}
'@

$proc = $null
$bitmaps = @()
try {
    $exe = Join-Path $root 'target\debug\ih-ui.exe'
    if (-not (Test-Path $exe)) {
        throw "no está el binario $exe. El paso de build tiene que correr antes."
    }
    $proc = Start-Process -FilePath $exe -WorkingDirectory $root -PassThru
    $deadline = (Get-Date).AddSeconds(30)
    $hwnd = [IntPtr]::Zero
    while ((Get-Date) -lt $deadline) {
        if ($proc.HasExited) {
            throw "ih-ui terminó con código $($proc.ExitCode) antes de abrir la ventana"
        }
        $hwnd = [IhShot]::FindWindow($null, 'Iglesia Hub')
        if ($hwnd -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 250
    }
    if ($hwnd -eq [IntPtr]::Zero) {
        $titles = [IhShot]::VisibleTitles()
        throw "no apareció la ventana 'Iglesia Hub'. Ventanas visibles: $titles"
    }

    # SW_RESTORE = 9. SWP_NOSIZE | SWP_SHOWWINDOW = 0x0041. La deja en pantalla.
    [IhShot]::ShowWindow($hwnd, 9) | Out-Null
    [IhShot]::SetWindowPos($hwnd, [IntPtr]::Zero, 40, 40, 0, 0, 0x0041) | Out-Null
    [IhShot]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Seconds 6

    $screen = $null
    $printed = $null
    try {
        $screen = [IhShot]::FromScreen($hwnd)
        $bitmaps += $screen
    } catch {
        Note "CopyFromScreen no pudo leer la ventana: $($_.Exception.Message)"
    }
    try {
        $printed = [IhShot]::FromPrint($hwnd)
        $bitmaps += $printed
    } catch {
        Note "PrintWindow no pudo leer la ventana: $($_.Exception.Message)"
    }

    $chosen = $null
    $how = $null
    $same = $true
    $color = '#000000'
    foreach ($pair in @(
            @{ bmp = $screen; name = 'CopyFromScreen' },
            @{ bmp = $printed; name = 'PrintWindow' }
        )) {
        if (-not $pair.bmp) { continue }
        $local = ''
        $uniform = [IhShot]::IsUniform($pair.bmp, [ref]$local)
        if (-not $uniform) {
            $chosen = $pair.bmp
            $how = $pair.name
            $same = $false
            $color = $local
            break
        }
        if (-not $chosen) {
            $chosen = $pair.bmp
            $how = $pair.name
            $same = $true
            $color = $local
        }
    }
    if (-not $chosen) {
        throw 'no se pudo leer ni la pantalla ni la ventana'
    }

    $chosen.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
    $detail = "Captura $how $($chosen.Width)x$($chosen.Height) en $png."
    if ($same) {
        Note "$detail Salió de un solo color ($color). GPUI no pintó la ventana, o el present no llegó al framebuffer."
        exit 1
    }
    Note "$detail No es un color plano."
} catch {
    $panic = Join-Path $env:TEMP 'ih-ui-panic.log'
    if (Test-Path $panic) {
        Note (Get-Content -Raw $panic)
    }
    Note "La captura falló: $($_.Exception.Message)"
    exit 1
} finally {
    if ($proc -and -not $proc.HasExited) {
        & taskkill.exe /PID $proc.Id /T /F *> $null
    }
    foreach ($bmp in $bitmaps) {
        if ($bmp) { $bmp.Dispose() }
    }
}
