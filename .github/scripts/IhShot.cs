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
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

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

    static Bitmap FromScreen(IntPtr hwnd)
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
            ProcessStartInfo psi = new ProcessStartInfo(exe);
            // El binario queda en target/debug. El repo está dos niveles arriba.
            string root = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(exe), "..", ".."));
            psi.WorkingDirectory = root;
            psi.UseShellExecute = false;
            psi.EnvironmentVariables["IH_UI_SIZE"] = "1600x900";
            proc = Process.Start(psi);

            DateTime deadline = DateTime.UtcNow.AddSeconds(30);
            IntPtr hwnd = IntPtr.Zero;
            while (DateTime.UtcNow < deadline)
            {
                if (proc.HasExited)
                {
                    Note("ih-ui terminó con código " + proc.ExitCode + " antes de abrir la ventana");
                    DumpPanic();
                    return 1;
                }
                hwnd = FindWindow(null, "Iglesia Hub");
                if (hwnd != IntPtr.Zero) break;
                System.Threading.Thread.Sleep(250);
            }
            if (hwnd == IntPtr.Zero)
            {
                Note("no apareció la ventana 'Iglesia Hub'. Ventanas visibles: " + VisibleTitles());
                DumpPanic();
                return 1;
            }

            ShowWindow(hwnd, 9);
            SetWindowPos(hwnd, IntPtr.Zero, 40, 40, 0, 0, 0x0041);
            SetForegroundWindow(hwnd);
            System.Threading.Thread.Sleep(6000);

            try
            {
                screen = FromScreen(hwnd);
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
            Note(detail + " No es un color plano.");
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
        string panic = Path.Combine(Path.GetTempPath(), "ih-ui-panic.log");
        if (File.Exists(panic)) Note(File.ReadAllText(panic));
    }
}
