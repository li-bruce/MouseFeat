using System;
using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;

namespace MouseFeat
{
    // Desktop-only integration check. No synthesized clicks, cursor movement, or focus changes.
    internal static class OverlayChecks
    {
        public static void Run()
        {
            Check(MouseTarget() == IntPtr.Zero, "run the desktop check before the real overlay");
            IntPtr foreground = GetForegroundWindow();
            int painted = 0, sampled = 0;
            var overlay = new Overlay((g, origin, frame) => {
                Check(painted == sampled, "missing per-frame opacity");
                painted++;
            }, dpi => 64, () => {
                Check(painted == ++sampled, "opacity must be sampled after paint");
                return 0;
            });
            IntPtr window;
            using (overlay)
            {
                overlay.Start();
                Await(overlay, () => overlay.FrameCount >= 3, "startup");
                window = MouseTarget();
                Check(window != IntPtr.Zero && IsWindowVisible(window), "mouse registration and visibility");
                const int styles = 8 | 0x20 | 0x80 | 0x80000 | 0x08000000;
                Check((GetWindowLong(window, -20) & styles) == styles,
                    "topmost, transparent, tool window, layered, no-activate");
                CheckHitTest(window);
                Check(GetForegroundWindow() == foreground, "foreground changed on show");

                overlay.SetVisible(false);
                Await(overlay, () => !IsWindowVisible(window), "pause");
                int paused = overlay.FrameCount;
                Thread.Sleep(120);
                Check(overlay.FrameCount == paused && MouseTarget() == IntPtr.Zero, "pause rendering and input");
                overlay.SetVisible(true);
                Await(overlay, () => overlay.FrameCount >= paused + 2, "resume");
                Check(IsWindowVisible(window) && MouseTarget() == window, "resume input");
                Check(GetForegroundWindow() == foreground, "foreground changed on resume");
            }
            Check(overlay.Error == null && !IsWindow(window) && MouseTarget() == IntPtr.Zero, "shutdown");
            Check(painted == sampled && sampled == overlay.FrameCount, "one alpha sample per frame");
        }

        private static void CheckHitTest(IntPtr window)
        {
            Rect rect;
            Check(GetWindowRect(window, out rect), "screen bounds");
            var center = new Point((rect.Left + rect.Right) / 2, (rect.Top + rect.Bottom) / 2);
            IntPtr hit = WindowFromPoint(center);
            Check(hit != IntPtr.Zero && hit != window, "system hit-test at overlay center");
            int position = (center.X & 0xffff) | (center.Y << 16);
            IntPtr result;
            Check(SendMessageTimeout(window, 0x84, IntPtr.Zero, new IntPtr(position), 2, 500, out result)
                != IntPtr.Zero && result == new IntPtr(-1), "WM_NCHITTEST must return HTTRANSPARENT");
        }

        private static IntPtr MouseTarget()
        {
            var devices = new RawDevice[16];
            uint count = (uint)devices.Length;
            uint found = GetRegisteredRawInputDevices(devices, ref count, (uint)Marshal.SizeOf(typeof(RawDevice)));
            Check(found != uint.MaxValue, "query registered devices");
            for (int i = 0; i < found; i++)
                if (devices[i].Page == 1 && devices[i].Usage == 2)
                {
                    Check(devices[i].Flags == 0x100, "background mouse input without interception");
                    return devices[i].Target;
                }
            return IntPtr.Zero;
        }

        private static void Await(Overlay overlay, Func<bool> condition, string message)
        {
            var timeout = Stopwatch.StartNew();
            while (!condition())
            {
                if (overlay.Error != null) throw new InvalidOperationException(message, overlay.Error);
                Check(timeout.ElapsedMilliseconds < 3000, message);
                Thread.Sleep(10);
            }
        }

        private static void Check(bool passed, string message)
        {
            if (!passed) throw new InvalidOperationException("Overlay check failed: " + message);
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct RawDevice { public ushort Page, Usage; public uint Flags; public IntPtr Target; }
        [StructLayout(LayoutKind.Sequential)]
        private struct Rect { public int Left, Top, Right, Bottom; }

        [DllImport("user32")] private static extern IntPtr GetForegroundWindow();
        [DllImport("user32")] private static extern bool IsWindow(IntPtr h);
        [DllImport("user32")] private static extern bool IsWindowVisible(IntPtr h);
        [DllImport("user32")] private static extern int GetWindowLong(IntPtr h, int index);
        [DllImport("user32")] private static extern bool GetWindowRect(IntPtr h, out Rect rect);
        [DllImport("user32")] private static extern IntPtr WindowFromPoint(Point point);
        [DllImport("user32")] private static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
        [DllImport("user32")] private static extern uint GetRegisteredRawInputDevices([Out] RawDevice[] devices, ref uint count, uint size);
    }
}
