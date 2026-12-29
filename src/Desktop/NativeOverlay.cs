using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace MouseFeat
{
    // This window never owns focus, captures the mouse or changes the system cursor.
    internal sealed class NativeOverlay : NativeWindow, IDisposable
    {
        private const int WM_INPUT = 0xFF, WM_DISPLAYCHANGE = 0x7E, WM_NCHITTEST = 0x84;
        private const int WS_EX_TOPMOST = 8, WS_EX_TRANSPARENT = 0x20, WS_EX_TOOLWINDOW = 0x80,
                          WS_EX_LAYERED = 0x80000, WS_EX_NOACTIVATE = 0x08000000;
        private static readonly uint PacketSize = (uint)Marshal.SizeOf(typeof(MousePacket));
        private static readonly uint HeaderSize = (uint)(8 + 2 * IntPtr.Size);
        private int clicks, wheel;
        private bool registered, lastLeft, lastRight;
        private IntPtr monitor;
        private Rectangle bounds;
        internal int RefreshRate { get; private set; }
        internal bool HasInput { get; private set; }

        internal NativeOverlay()
        {
            Point cursor;
            GetCursorPos(out cursor);
            CreateHandle(new CreateParams {
                Style = unchecked((int)0x80000000), // WS_POPUP
                ExStyle = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                X = cursor.X, Y = cursor.Y, Width = 1, Height = 1
            });
        }

        internal static void Wake(IntPtr window)
        {
            if (window != IntPtr.Zero) PostMessage(window, 0x8001, IntPtr.Zero, IntPtr.Zero);
        }

        internal void Show()
        {
            registered = MouseInput(true);
            ShowWindow(Handle, 4); // SW_SHOWNOACTIVATE
        }

        internal void Hide()
        {
            if (registered) MouseInput(false);
            registered = lastLeft = lastRight = HasInput = false;
            wheel = clicks = 0;
            ShowWindow(Handle, 0);
        }

        public void Dispose()
        {
            if (Handle == IntPtr.Zero) return;
            Hide();
            DestroyHandle();
        }

        private bool MouseInput(bool on)
        {
            // Generic Desktop / Mouse only. RIDEV_INPUTSINK leaves legacy input intact.
            var device = new RawDevice { Page = 1, Usage = 2, Flags = on ? 0x100 : 1,
                Target = on ? Handle : IntPtr.Zero };
            return RegisterRawInputDevices(ref device, 1, (uint)Marshal.SizeOf(typeof(RawDevice)));
        }

        internal bool Pump()
        {
            // Bound the work per pass so even a high-polling-rate mouse cannot starve drawing.
            Msg message;
            for (int i = 0; i < 512 && PeekMessage(out message, IntPtr.Zero, 0, 0, 1); i++)
            {
                if (message.Id == 0x12) return false; // WM_QUIT
                DispatchMessage(ref message);
            }
            return Handle != IntPtr.Zero;
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == WM_NCHITTEST) { m.Result = new IntPtr(-1); return; } // HTTRANSPARENT
            if (m.Msg == WM_DISPLAYCHANGE) monitor = IntPtr.Zero;
            if (m.Msg == WM_INPUT && registered)
            {
                MousePacket packet;
                uint bytes = PacketSize;
                if (GetRawInputData(m.LParam, 0x10000003, out packet, ref bytes, HeaderSize) == PacketSize
                    && packet.Type == 0)
                {
                    HasInput = true;
                    if ((packet.Buttons & 1) != 0) clicks++;
                    if ((packet.Buttons & 4) != 0) clicks++;
                    if ((packet.Buttons & 0x400) != 0) wheel += packet.Wheel;
                }
            }
            base.WndProc(ref m);
        }

        internal bool Sample(out PointerFrame frame)
        {
            frame = new PointerFrame();
            Point p;
            if (!GetCursorPos(out p)) return false;

            IntPtr current = MonitorFromPoint(p, 2); // MONITOR_DEFAULTTONEAREST
            if (monitor != current || bounds.IsEmpty)
            {
                var screen = Screen.FromPoint(p);
                bounds = screen.Bounds;
                var mode = new DisplayMode { Size = (ushort)Marshal.SizeOf(typeof(DisplayMode)) };
                RefreshRate = EnumDisplaySettings(screen.DeviceName, -1, ref mode) &&
                    mode.Hz >= 30 ? Math.Min(mode.Hz, 240) : 60;
                monitor = current;
            }

            frame.X = p.X;
            frame.Y = p.Y;
            frame.Bounds = bounds;
            frame.DpiScale = Math.Max(1, GetDpiForWindow(Handle) / 96f);
            frame.Left = GetAsyncKeyState(1) < 0;
            frame.Right = GetAsyncKeyState(2) < 0;
            frame.Clicks = clicks;
            // Also react to a held press when a device did not provide a raw event.
            if (clicks == 0 && ((frame.Left && !lastLeft) || (frame.Right && !lastRight))) frame.Clicks++;
            lastLeft = frame.Left;
            lastRight = frame.Right;
            frame.Wheel = wheel / 120;
            wheel %= 120; // retain partial deltas from high-resolution wheels
            clicks = 0;
            HasInput = false;
            return true;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct RawDevice { public ushort Page, Usage; public int Flags; public IntPtr Target; }

        [StructLayout(LayoutKind.Sequential)]
        private struct MousePacket
        {
            public uint Type, Size;
            public IntPtr Device, WParam;
            public ushort Flags, Padding, Buttons;
            public short Wheel;
            public uint RawButtons;
            public int X, Y;
            public uint Extra;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Msg
        {
            public IntPtr Window;
            public uint Id;
            public IntPtr WParam, LParam;
            public int Time;
            public Point Point;
            public int Reserved;
        }

        // Only the size and refresh rate fields of DEVMODEW are needed.
        [StructLayout(LayoutKind.Explicit, Size = 220)]
        private struct DisplayMode
        {
            [FieldOffset(68)] public ushort Size;
            [FieldOffset(184)] public int Hz;
        }

        [DllImport("user32")] private static extern bool ShowWindow(IntPtr h, int cmd);
        [DllImport("user32")] private static extern bool GetCursorPos(out Point point);
        [DllImport("user32")] private static extern short GetAsyncKeyState(int key);
        [DllImport("user32")] private static extern uint GetDpiForWindow(IntPtr h);
        [DllImport("user32")] private static extern IntPtr MonitorFromPoint(Point p, int flags);
        [DllImport("user32", CharSet = CharSet.Unicode)] private static extern bool EnumDisplaySettings(string device, int index, ref DisplayMode mode);
        [DllImport("user32")] private static extern bool RegisterRawInputDevices(ref RawDevice device, uint count, uint size);
        [DllImport("user32")] private static extern uint GetRawInputData(IntPtr h, uint cmd, out MousePacket data, ref uint bytes, uint header);
        [DllImport("user32", CharSet = CharSet.Unicode)] private static extern bool PeekMessage(out Msg msg, IntPtr h, uint min, uint max, uint action);
        [DllImport("user32", CharSet = CharSet.Unicode)] private static extern IntPtr DispatchMessage(ref Msg msg);
        [DllImport("user32", CharSet = CharSet.Unicode)] private static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    }
}
