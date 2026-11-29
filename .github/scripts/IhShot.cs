// Captura la ventana de ih-ui. Se compila con el csc de .NET Framework
// (System.Drawing de verdad). Add-Type de PowerShell 7 no puede referenciar
// System.Drawing.Common ni System.Private.CoreLib en ese runner.
// C# 5 a propósito: el csc de Framework no acepta sintaxis más nueva.
// Exit 0 si el PNG tiene más de un color. Exit 1 si no.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

class IhShot
{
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
    static extern bool SetCursorPos(int x, int y);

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

    class Session
    {
        public Process Proc;
        public IntPtr Hwnd;
        public RECT Placed;
        public bool Overflow;
        public FrameCount Frames;
    }

    class FrameCount
    {
        public int N;
        public int H;
        public int B;
        public int A;
    }

    // Cada render de la raíz escribe "F". El pipe no tiene que llenarse.
    static void DrainFrames(Process proc, FrameCount frames)
    {
        Thread t = new Thread(delegate ()
        {
            try
            {
                string line;
                while ((line = proc.StandardOutput.ReadLine()) != null)
                {
                    if (line == "F") Interlocked.Increment(ref frames.N);
                else if (line == "H") Interlocked.Increment(ref frames.H);
                else if (line == "B") Interlocked.Increment(ref frames.B);
                else if (line == "A") Interlocked.Increment(ref frames.A);
                }
            }
            catch (Exception)
            {
            }
        });
        t.IsBackground = true;
        t.Start();
    }

    static void DrainErrors(Process proc)
    {
        Thread t = new Thread(delegate ()
        {
            try
            {
                while (proc.StandardError.ReadLine() != null)
                {
                }
            }
            catch (Exception)
            {
            }
        });
        t.IsBackground = true;
        t.Start();
    }

    // Ventana ya pintada, sin input. % de un núcleo: 100 es un núcleo entero.
    // Los cuadros son renders de la raíz en esos 3 s, no el vsync.
    static bool SampleCpu(Process proc, FrameCount frames, string label, string variant)
    {
        if (proc == null || proc.HasExited || frames == null)
        {
            Note("CPU " + label + ": no se pudo medir.");
            return false;
        }
        // Un move bajo el cursor, o el arranque, deja 1 s de presents.
        // El cursor va a la barra de tareas y se espera a que esa ventana cierre.
        SetCursorPos(GetSystemMetrics(0) / 2, GetSystemMetrics(1) - 1);
        Thread.Sleep(1500);
        if (proc.HasExited)
        {
            Note("CPU " + label + ": no se pudo medir.");
            return false;
        }
        proc.Refresh();
        TimeSpan start = proc.TotalProcessorTime;
        int before = Interlocked.CompareExchange(ref frames.N, 0, 0);
        int beforeH = Interlocked.CompareExchange(ref frames.H, 0, 0);
        int beforeB = Interlocked.CompareExchange(ref frames.B, 0, 0);
        int beforeA = Interlocked.CompareExchange(ref frames.A, 0, 0);
        Thread.Sleep(3000);
        if (proc.HasExited)
        {
            Note("CPU " + label + ": no se pudo medir.");
            return false;
        }
        proc.Refresh();
        int after = Interlocked.CompareExchange(ref frames.N, 0, 0);
        int afterH = Interlocked.CompareExchange(ref frames.H, 0, 0);
        int afterB = Interlocked.CompareExchange(ref frames.B, 0, 0);
        int afterA = Interlocked.CompareExchange(ref frames.A, 0, 0);
        int cuadros = after - before;
        int header = afterH - beforeH;
        int escenario = afterB - beforeB;
        int faders = afterA - beforeA;
        if (cuadros < 0) cuadros = 0;
        if (header < 0) header = 0;
        if (escenario < 0) escenario = 0;
        if (faders < 0) faders = 0;
        double used = (proc.TotalProcessorTime - start).TotalMilliseconds;
        double pct = used / 3000.0 * 100.0;
        Note(string.Format(
            CultureInfo.InvariantCulture,
            "CPU {0}: {1:0.0}% de un núcleo ({2:0} ms en 3 s, {3} cuadros).",
            label, pct, used, cuadros));
        Note(string.Format(
            CultureInfo.InvariantCulture,
            "{{\"variante\":\"{0}\",\"pct\":{1:0.0},\"ms\":{2:0},\"cuadros\":{3},\"header\":{4},\"escenario\":{5},\"faders\":{6}}}",
            variant, pct, used, cuadros, header, escenario, faders));
        return true;
    }

    static void Kill(Process proc)
    {
        if (proc == null) return;
        try
        {
            if (!proc.HasExited)
            {
                ProcessStartInfo kill = new ProcessStartInfo(
                    "taskkill.exe",
                    "/PID " + proc.Id + " /T /F");
                kill.CreateNoWindow = true;
                kill.UseShellExecute = false;
                Process killer = Process.Start(kill);
                if (killer != null) killer.WaitForExit();
                proc.WaitForExit(5000);
            }
        }
        catch (Exception)
        {
        }
        DateTime deadline = DateTime.UtcNow.AddSeconds(5);
        while (DateTime.UtcNow < deadline)
        {
            if (FindWindow(null, "Iglesia Hub") == IntPtr.Zero) return;
            System.Threading.Thread.Sleep(100);
        }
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

    static Session OpenSettled(
        string exe, string extraArgs, string logicalSize, int fitW, int fitH, RECT work, int screenW)
    {
        ProcessStartInfo psi = new ProcessStartInfo(exe);
        string root = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(exe), "..", ".."));
        psi.WorkingDirectory = root;
        psi.UseShellExecute = false;
        psi.RedirectStandardOutput = true;
        psi.RedirectStandardError = true;
        psi.EnvironmentVariables["IH_UI_SIZE"] = logicalSize;
        psi.EnvironmentVariables["IH_FRAME_TRACE"] = "1";
        if (!string.IsNullOrEmpty(extraArgs)) psi.Arguments = extraArgs;
        Process proc = Process.Start(psi);
        FrameCount frames = new FrameCount();
        if (proc != null)
        {
            DrainFrames(proc, frames);
            DrainErrors(proc);
        }

        DateTime deadline = DateTime.UtcNow.AddSeconds(30);
        IntPtr hwnd = IntPtr.Zero;
        while (DateTime.UtcNow < deadline)
        {
            if (proc.HasExited)
            {
                Note("ih-ui " + extraArgs + " terminó con código " + proc.ExitCode + " antes de abrir la ventana");
                DumpPanic();
                return null;
            }
            hwnd = FindWindow(null, "Iglesia Hub");
            if (hwnd != IntPtr.Zero) break;
            System.Threading.Thread.Sleep(250);
        }
        if (hwnd == IntPtr.Zero)
        {
            Note("no apareció la ventana 'Iglesia Hub' (" + extraArgs + "). Ventanas visibles: " + VisibleTitles());
            DumpPanic();
            Kill(proc);
            return null;
        }

        ShowWindow(hwnd, 9);
        SetWindowPos(hwnd, IntPtr.Zero, 0, 0, fitW, fitH, 0x0040);
        SetForegroundWindow(hwnd);
        System.Threading.Thread.Sleep(6000);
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

        Session session = new Session();
        session.Proc = proc;
        session.Hwnd = hwnd;
        session.Frames = frames;
        if (!VisibleFrame(hwnd, out session.Placed))
        {
            if (!GetWindowRect(hwnd, out session.Placed))
            {
                Note("GetWindowRect falló después de ubicar la ventana (" + extraArgs + ")");
                Kill(proc);
                return null;
            }
        }
        session.Overflow = session.Placed.Left < 0 || session.Placed.Top < 0
            || session.Placed.Right > screenW || session.Placed.Bottom > work.Bottom;
        string tag = string.IsNullOrEmpty(extraArgs) ? "consola" : extraArgs;
        Note(string.Format(
            "Ventana {0} visible en ({1},{2})-({3},{4}).",
            tag, session.Placed.Left, session.Placed.Top, session.Placed.Right, session.Placed.Bottom));
        return session;
    }

    static bool MeasureVariant(
        string exe, string extraArgs, string label, string variant, string logicalSize, int fitW, int fitH, RECT work, int screenW)
    {
        try
        {
            Session session = OpenSettled(exe, extraArgs, logicalSize, fitW, fitH, work, screenW);
            if (session == null)
            {
                Note("CPU " + label + ": no se pudo medir.");
                return false;
            }
            bool ok = SampleCpu(session.Proc, session.Frames, label, variant);
            Kill(session.Proc);
            return ok;
        }
        catch (Exception ex)
        {
            Note("CPU " + label + ": no se pudo medir. " + ex.Message);
            return false;
        }
    }

    static int Main(string[] args)
    {
        if (args.Length < 2)
        {
            Note("Uso: IhShot.exe <ih-ui.exe> <salida.png>");
            return 1;
        }
        string exe = args[0];
        string png = args[1];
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

            string logicalSize = logicalW + "x" + logicalH;
            bool cpuOk = true;
            if (!MeasureVariant(exe, "--empty", "(a) ventana vacía", "a", logicalSize, fitW, fitH, work, screenW))
                cpuOk = false;
            if (!MeasureVariant(exe, "--muted", "(b) consola muteada", "b", logicalSize, fitW, fitH, work, screenW))
                cpuOk = false;
            if (!MeasureVariant(exe, "--pulse", "(d) ventana vacía con notify", "d", logicalSize, fitW, fitH, work, screenW))
                cpuOk = false;

            Session session = OpenSettled(exe, "", logicalSize, fitW, fitH, work, screenW);
            if (session == null) return 1;
            proc = session.Proc;
            IntPtr hwnd = session.Hwnd;
            RECT placed = session.Placed;
            bool overflow = session.Overflow;
            if (!SampleCpu(proc, session.Frames, "(c) consola con medidor", "c")) cpuOk = false;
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
            Note(detail + " No es un color plano.");
            if (!cpuOk)
            {
                Note("Faltó alguna medición de CPU.");
                return 1;
            }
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
            Kill(proc);
            if (screen != null) screen.Dispose();
            if (printed != null) printed.Dispose();
        }
    }

    static void DumpPanic()
    {
        string panic = Path.Combine(Path.GetTempPath(), "ih-ui-panic.log");
        if (File.Exists(panic)) Note(File.ReadAllText(panic));
    }
}
