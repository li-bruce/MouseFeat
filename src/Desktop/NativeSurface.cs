using System;
using System.ComponentModel;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

namespace MouseFeat
{
    // GDI+ paints directly into the premultiplied BGRA bits used by UpdateLayeredWindow.
    // Reallocate only when the physical surface size changes.
    internal sealed class NativeSurface : IDisposable
    {
        private IntPtr dc, dib, original;
        private Bitmap bitmap;
        private Graphics graphics;

        internal void Draw(IntPtr handle, int side, PointerFrame frame,
                           Action<Graphics, PointF, PointerFrame> paint, Func<byte> opacity)
        {
            if (bitmap == null || bitmap.Width != side) Resize(side);
            var origin = new Point(frame.X - side / 2, frame.Y - side / 2);
            var source = Point.Empty;
            var size = new Size(side, side);
            graphics.Clear(Color.Transparent);
            GraphicsState state = graphics.Save();
            try { paint(graphics, origin, frame); }
            finally { graphics.Restore(state); }
            graphics.Flush(FlushIntention.Sync);
            // Sample after paint so the compositor receives this frame's opacity.
            var blend = new Blend { Alpha = opacity == null ? (byte)255 : opacity(), Format = 1 }; // AC_SRC_ALPHA
            if (!UpdateLayeredWindow(handle, IntPtr.Zero, ref origin, ref size, dc, ref source,
                                     0, ref blend, 2)) // ULW_ALPHA
                throw new Win32Exception(Marshal.GetLastWin32Error());
        }

        private void Resize(int side)
        {
            Dispose();
            dc = CreateCompatibleDC(IntPtr.Zero);
            if (dc == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            var info = new DibHeader { Size = 40, Width = side, Height = -side, Planes = 1, Bits = 32 };
            IntPtr pixels;
            dib = CreateDIBSection(dc, ref info, 0, out pixels, IntPtr.Zero, 0);
            if (dib == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            original = SelectObject(dc, dib);
            if (original == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            bitmap = new Bitmap(side, side, side * 4, PixelFormat.Format32bppPArgb, pixels);
            graphics = Graphics.FromImage(bitmap);
            graphics.PageUnit = GraphicsUnit.Pixel;
            graphics.SmoothingMode = SmoothingMode.AntiAlias;
        }

        public void Dispose()
        {
            if (graphics != null) { graphics.Dispose(); graphics = null; }
            if (bitmap != null) { bitmap.Dispose(); bitmap = null; }
            if (original != IntPtr.Zero) SelectObject(dc, original);
            if (dib != IntPtr.Zero) DeleteObject(dib);
            if (dc != IntPtr.Zero) DeleteDC(dc);
            dc = dib = original = IntPtr.Zero;
        }

        [StructLayout(LayoutKind.Sequential, Size = 40)]
        private struct DibHeader { public int Size, Width, Height; public ushort Planes, Bits; }
        [StructLayout(LayoutKind.Sequential)]
        private struct Blend { public byte Operation, Flags, Alpha, Format; }

        [DllImport("gdi32", SetLastError = true)] private static extern IntPtr CreateCompatibleDC(IntPtr h);
        [DllImport("gdi32", SetLastError = true)] private static extern IntPtr CreateDIBSection(IntPtr h, ref DibHeader info, uint usage, out IntPtr pixels, IntPtr file, uint offset);
        [DllImport("gdi32", SetLastError = true)] private static extern IntPtr SelectObject(IntPtr h, IntPtr obj);
        [DllImport("gdi32")] private static extern bool DeleteObject(IntPtr h);
        [DllImport("gdi32")] private static extern bool DeleteDC(IntPtr h);
        [DllImport("user32", SetLastError = true)] private static extern bool UpdateLayeredWindow(IntPtr h, IntPtr dst, ref Point dest, ref Size size, IntPtr source, ref Point from, uint key, ref Blend blend, uint flags);
    }
}
