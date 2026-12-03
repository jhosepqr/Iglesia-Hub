// Captura la ventana de ih-video-spike. Se compila con el csc de .NET Framework
// (System.Drawing de verdad). Add-Type de PowerShell 7 no puede referenciar
// System.Drawing.Common ni System.Private.CoreLib en ese runner.
// C# 5 a propósito: el csc de Framework no acepta sintaxis más nueva.
// Exit 0 si el PNG tiene más de un color y el JSON trae frames presentados.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

class IhVideoShot
{
    const string WindowTitle = "Iglesia Hub video";

    delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindow(string cls, string title);

    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr hwnd, int cmd);

    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

    [DllImport("user32.dll")]
    static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    [DllImport("user32.dll")]
    static extern bool IsWindowVisible(IntPtr hwnd);

    [DllImport("user32.dll")]
    static extern bool EnumWindows(EnumProc cb, IntPtr lparam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetWindowText(IntPtr hwnd, StringBuilder sb, int max);

    [DllImport("user32.dll")]
    static extern bool SetProcessDpiAwarenessContext(IntPtr value);

    [DllImport("user32.dll")]
    static extern bool SetProcessDPIAware();

    [DllImport("user32.dll")]
    static extern int GetSystemMetrics(int index);

    [DllImport("user32.dll")]
    static extern uint GetDpiForSystem();

    [DllImport("user32.dll")]
    static extern bool SystemParametersInfo(uint action, uint param, ref RECT rect, uint winIni);

    [DllImport("dwmapi.dll")]
    static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out RECT rect, int size);

    struct RECT
    {
        public int Left, Top, Right, Bottom;
    }

    static readonly List<string> Titles = new List<string>();

    static bool CollectTitle(IntPtr hwnd, IntPtr lparam)
    {
        if (!IsWindowVisible(hwnd)) return true;
        StringBuilder sb = new StringBuilder(512);
        GetWindowText(hwnd, sb, sb.Capacity);
        if (sb.Length > 0) Titles.Add(sb.ToString());
        return true;
    }

    static string VisibleTitles()
    {
        Titles.Clear();
        EnumWindows(CollectTitle, IntPtr.Zero);
        return string.Join(" | ", Titles.ToArray());
    }

    // El rectángulo visible, sin el margen transparente que GetWindowRect
    // incluye y que copia el escritorio de atrás.
    static bool VisibleFrame(IntPtr hwnd, out RECT rect)
    {
        rect = new RECT();
        // DWMWA_EXTENDED_FRAME_BOUNDS
        int hr = DwmGetWindowAttribute(hwnd, 9, out rect, Marshal.SizeOf(typeof(RECT)));
        return hr == 0 && rect.Right > rect.Left && rect.Bottom > rect.Top;
    }

    static Bitmap FromScreen(RECT rect)
    {
        int w = rect.Right - rect.Left;
        int h = rect.Bottom - rect.Top;
        if (w <= 0 || h <= 0)
            throw new InvalidOperationException("la ventana no tiene tamaño");
        Bitmap bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        using (Graphics g = Graphics.FromImage(bmp))
        {
            g.CopyFromScreen(rect.Left, rect.Top, 0, 0, new Size(w, h));
        }
        return bmp;
    }

    static Bitmap FromPrint(IntPtr hwnd)
    {
        RECT rect;
        if (!GetWindowRect(hwnd, out rect))
            throw new InvalidOperationException("GetWindowRect falló");
        int w = rect.Right - rect.Left;
        int h = rect.Bottom - rect.Top;
        if (w <= 0 || h <= 0)
            throw new InvalidOperationException("la ventana no tiene tamaño");
        Bitmap bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        using (Graphics g = Graphics.FromImage(bmp))
        {
            IntPtr hdc = g.GetHdc();
            bool ok = PrintWindow(hwnd, hdc, 2);
            g.ReleaseHdc(hdc);
            if (!ok)
            {
                bmp.Dispose();
                throw new InvalidOperationException("PrintWindow falló");
            }
        }
        return bmp;
    }

    static bool IsUniform(Bitmap bmp, out string color)
    {
        color = "#000000";
        if (bmp == null || bmp.Width == 0 || bmp.Height == 0) return true;
        BitmapData data = bmp.LockBits(
            new Rectangle(0, 0, bmp.Width, bmp.Height),
            ImageLockMode.ReadOnly,
            PixelFormat.Format32bppArgb);
        try
        {
            int absStride = Math.Abs(data.Stride);
            int bytes = absStride * bmp.Height;
            IntPtr origin = data.Stride >= 0
                ? data.Scan0
                : new IntPtr(data.Scan0.ToInt64() + (long)(bmp.Height - 1) * data.Stride);
            byte[] buf = new byte[bytes];
            Marshal.Copy(origin, buf, 0, bytes);
            byte b0 = buf[0];
            byte g0 = buf[1];
            byte r0 = buf[2];
            color = string.Format("#{0:X2}{1:X2}{2:X2}", r0, g0, b0);
            for (int y = 0; y < bmp.Height; y++)
            {
                int row = y * absStride;
                for (int x = 0; x < bmp.Width; x++)
                {
                    int i = row + x * 4;
                    if (buf[i] != b0 || buf[i + 1] != g0 || buf[i + 2] != r0) return false;
                }
            }
            return true;
        }
        finally
        {
            bmp.UnlockBits(data);
        }
    }

    static void Note(string message)
    {
        Console.WriteLine(message);
    }

    // Hay que llamarlo antes de leer la pantalla. Si no, un proceso DPI-unaware
    // ve una resolución virtual y la ventana no coincide con el escritorio.
    static void BecomeDpiAware()
    {
        // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
        if (SetProcessDpiAwarenessContext(new IntPtr(-4)))
        {
            Note("DPI: per-monitor v2");
            return;
        }
        if (SetProcessDPIAware())
        {
            Note("DPI: system");
            return;
        }
        Note("No pude marcar el proceso como DPI-aware.");
    }

    static RECT WorkArea()
    {
        RECT rect = new RECT();
        // SPI_GETWORKAREA. Excluye la barra de tareas.
        if (!SystemParametersInfo(0x0030, 0, ref rect, 0))
            throw new InvalidOperationException("no pude leer el área de trabajo");
        return rect;
    }

    // 1280×720 si entra en el área útil. Si no, lo más grande que entre,
    // siempre más chico que la pantalla completa.
    static void Fit(RECT work, int screenW, int screenH, out int w, out int h)
    {
        int maxW = work.Right - work.Left;
        int maxH = work.Bottom - work.Top;
        w = 1280;
        h = 720;
        if (w > maxW) w = maxW;
        if (h > maxH) h = maxH;
        if (w >= screenW) w = screenW - 1;
        if (h >= screenH) h = screenH - 1;
        if (w > maxW) w = maxW;
        if (h > maxH) h = maxH;
        if (w < 1 || h < 1)
            throw new InvalidOperationException("el área de trabajo no tiene tamaño");
    }

    static int Clamp(int value, int min, int max)
    {
        if (value < min) return min;
        if (value > max) return max;
        return value;
    }

    static bool StripBlack(Bitmap bmp, int x, int y, int w, int h)
    {
        for (int yy = y; yy < y + h; yy++)
        {
            for (int xx = x; xx < x + w; xx++)
            {
                Color c = bmp.GetPixel(xx, yy);
                if (c.R != 0 || c.G != 0 || c.B != 0) return false;
            }
        }
        return true;
    }

    // Una franja negra en el borde es pantalla de más, no la consola.
    static bool EdgeIsBlack(Bitmap bmp, out string where)
    {
        where = "";
        int n = 8;
        if (bmp.Width <= n * 2 || bmp.Height <= n * 2) return false;
        if (StripBlack(bmp, bmp.Width - n, 0, n, bmp.Height))
        {
            where = "derecha";
            return true;
        }
        if (StripBlack(bmp, 0, bmp.Height - n, bmp.Width, n))
        {
            where = "abajo";
            return true;
        }
        return false;
    }

    static long Presented(string json)
    {
        string key = "\"presentados\"";
        int at = json.IndexOf(key, StringComparison.Ordinal);
        if (at < 0) return -1;
        int colon = json.IndexOf(':', at + key.Length);
        if (colon < 0) return -1;
        int i = colon + 1;
        while (i < json.Length && (json[i] == ' ' || json[i] == '\n' || json[i] == '\r' || json[i] == '\t')) i++;
        int start = i;
        while (i < json.Length && char.IsDigit(json[i])) i++;
        if (start == i) return -1;
        long value;
        if (!long.TryParse(json.Substring(start, i - start), out value)) return -1;
        return value;
    }

    static bool WaitForReport(Process proc, string json, int seconds)
    {
        DateTime deadline = DateTime.UtcNow.AddSeconds(seconds);
        while (DateTime.UtcNow < deadline)
        {
            if (File.Exists(json))
            {
                FileInfo info = new FileInfo(json);
                if (info.Length > 2)
                {
                    System.Threading.Thread.Sleep(200);
                    return true;
                }
            }
            if (proc.HasExited)
            {
                Note("ih-video-spike terminó con código " + proc.ExitCode + " antes del JSON");
                DumpPanic();
                return false;
            }
            System.Threading.Thread.Sleep(250);
        }
        Note("pasaron " + seconds + " s y no está " + json);
        DumpPanic();
        return false;
    }

    static int Main(string[] args)
    {
        if (args.Length < 3)
        {
            Note("Uso: IhVideoShot.exe <ih-video-spike.exe> <salida.png> <reporte.json>");
            return 1;
        }
        string exe = args[0];
        string png = args[1];
        string json = args[2];
        if (!File.Exists(exe))
        {
            Note("no está el binario " + exe + ". El paso de build tiene que correr antes.");
            return 1;
        }

        Process proc = null;
        Bitmap screen = null;
        Bitmap printed = null;
        try
        {
            BecomeDpiAware();
            int screenW = GetSystemMetrics(0);
            int screenH = GetSystemMetrics(1);
            RECT work = WorkArea();
            int fitW;
            int fitH;
            Fit(work, screenW, screenH, out fitW, out fitH);
            uint dpi = GetDpiForSystem();
            if (dpi == 0) dpi = 96;
            // GPUI pide píxeles lógicos. El tamaño de afuera lo fuerza SetWindowPos.
            int logicalW = Clamp((int)Math.Round(fitW * 96.0 / dpi), 640, 3840);
            int logicalH = Clamp((int)Math.Round(fitH * 96.0 / dpi), 360, 2160);
            Note(string.Format(
                "Escritorio {0}x{1}, área útil {2}x{3} en ({4},{5}), DPI {6}. Ventana {7}x{8} en 0,0.",
                screenW, screenH, work.Right - work.Left, work.Bottom - work.Top,
                work.Left, work.Top, dpi, fitW, fitH));

            ProcessStartInfo psi = new ProcessStartInfo(exe);
            // El binario queda en target/release. El repo está dos niveles arriba.
            string root = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(exe), "..", ".."));
            psi.WorkingDirectory = root;
            psi.UseShellExecute = false;
            psi.EnvironmentVariables["IH_VIDEO_SIZE"] = logicalW + "x" + logicalH;
            psi.EnvironmentVariables["IH_VIDEO_REPORT"] = json;
            psi.Arguments = "--duration 120";
            psi.EnvironmentVariables["IH_VIDEO_SECONDS"] = "120";
            psi.EnvironmentVariables["IH_VIDEO_HOLD"] = "30";
            psi.EnvironmentVariables["IH_VIDEO_FPS"] = "30";
            psi.EnvironmentVariables["IH_VIDEO_CLIP_FRAMES"] = "30";
            proc = Process.Start(psi);

            DateTime deadline = DateTime.UtcNow.AddSeconds(90);
            IntPtr hwnd = IntPtr.Zero;
            while (DateTime.UtcNow < deadline)
            {
                if (proc.HasExited)
                {
                    Note("ih-video-spike terminó con código " + proc.ExitCode + " antes de abrir la ventana");
                    DumpPanic();
                    return 1;
                }
                hwnd = FindWindow(null, WindowTitle);
                if (hwnd != IntPtr.Zero) break;
                System.Threading.Thread.Sleep(250);
            }
            if (hwnd == IntPtr.Zero)
            {
                Note("no apareció la ventana '" + WindowTitle + "'. Ventanas visibles: " + VisibleTitles());
                DumpPanic();
                return 1;
            }

            ShowWindow(hwnd, 9);
            // SWP_SHOWWINDOW. Sin SWP_NOSIZE: el rectángulo queda en 0,0
            // y dentro del área útil, por encima de la barra de tareas.
            SetWindowPos(hwnd, IntPtr.Zero, 0, 0, fitW, fitH, 0x0040);
            SetForegroundWindow(hwnd);
            // El spike codifica, decodifica 120 s y recién ahí escribe el JSON.
            // La ventana ya está en 0,0 mientras tanto.
            if (!WaitForReport(proc, json, 300)) return 1;
            Note(File.ReadAllText(json));
            SetWindowPos(hwnd, IntPtr.Zero, 0, 0, fitW, fitH, 0x0040);
            System.Threading.Thread.Sleep(500);
            RECT frame;
            RECT outer;
            if (VisibleFrame(hwnd, out frame) && GetWindowRect(hwnd, out outer))
            {
                int dx = -frame.Left;
                int dy = -frame.Top;
                if (dx != 0 || dy != 0)
                {
                    SetWindowPos(hwnd, IntPtr.Zero, outer.Left + dx, outer.Top + dy, fitW, fitH, 0x0040);
                }
            }
            System.Threading.Thread.Sleep(1000);

            RECT placed;
            if (!VisibleFrame(hwnd, out placed))
            {
                if (!GetWindowRect(hwnd, out placed))
                    throw new InvalidOperationException("GetWindowRect falló después de ubicar la ventana");
            }
            bool overflow = placed.Left < 0 || placed.Top < 0
                || placed.Right > screenW || placed.Bottom > work.Bottom;
            Note(string.Format(
                "Ventana visible en ({0},{1})-({2},{3}).",
                placed.Left, placed.Top, placed.Right, placed.Bottom));
            if (overflow)
            {
                Note(string.Format(
                    "La ventana se sale del área útil ({0},{1})-({2},{3}).",
                    work.Left, work.Top, work.Right, work.Bottom));
            }

            try
            {
                screen = FromScreen(placed);
            }
            catch (Exception ex)
            {
                Note("CopyFromScreen no pudo leer la ventana: " + ex.Message);
            }
            try
            {
                printed = FromPrint(hwnd);
            }
            catch (Exception ex)
            {
                Note("PrintWindow no pudo leer la ventana: " + ex.Message);
            }

            Bitmap chosen = null;
            string how = null;
            bool same = true;
            string color = "#000000";
            Bitmap[] order = new Bitmap[] { screen, printed };
            string[] names = new string[] { "CopyFromScreen", "PrintWindow" };
            for (int n = 0; n < order.Length; n++)
            {
                if (order[n] == null) continue;
                string local;
                bool uniform = IsUniform(order[n], out local);
                if (!uniform)
                {
                    chosen = order[n];
                    how = names[n];
                    same = false;
                    color = local;
                    break;
                }
                if (chosen == null)
                {
                    chosen = order[n];
                    how = names[n];
                    same = true;
                    color = local;
                }
            }
            if (chosen == null)
            {
                Note("no se pudo leer ni la pantalla ni la ventana");
                return 1;
            }

            string dir = Path.GetDirectoryName(png);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir)) Directory.CreateDirectory(dir);
            chosen.Save(png, ImageFormat.Png);
            string detail = string.Format(
                "Captura {0} {1}x{2} en {3}.",
                how, chosen.Width, chosen.Height, png);
            if (same)
            {
                Note(detail + " Salió de un solo color (" + color + "). GPUI no pintó la ventana, o el present no llegó al framebuffer.");
                return 1;
            }
            string edge;
            if (EdgeIsBlack(chosen, out edge))
            {
                Note(detail + " Tiene una franja negra al borde " + edge + ". La ventana no entró en el escritorio.");
                return 1;
            }
            if (overflow)
            {
                Note(detail + " No es un color plano, pero el rectángulo se sale de la pantalla.");
                return 1;
            }
            long presented = Presented(File.ReadAllText(json));
            if (presented < 1)
            {
                Note(detail + " No es un color plano, pero presentados=" + presented + ". No hay un frame de video.");
                return 1;
            }
            Note(detail + " No es un color plano. Frames presentados: " + presented + ".");
            return 0;
        }
        catch (Exception ex)
        {
            Note("La captura falló: " + ex.Message);
            DumpPanic();
            return 1;
        }
        finally
        {
            if (proc != null && !proc.HasExited)
            {
                try
                {
                    ProcessStartInfo kill = new ProcessStartInfo(
                        "taskkill.exe",
                        "/PID " + proc.Id + " /T /F");
                    kill.CreateNoWindow = true;
                    kill.UseShellExecute = false;
                    Process killer = Process.Start(kill);
                    if (killer != null) killer.WaitForExit();
                }
                catch (Exception)
                {
                }
            }
            if (screen != null) screen.Dispose();
            if (printed != null) printed.Dispose();
        }
    }

    static void DumpPanic()
    {
        string panic = Path.Combine(Path.GetTempPath(), "ih-video-spike-panic.log");
        if (File.Exists(panic)) Note(File.ReadAllText(panic));
    }
}
