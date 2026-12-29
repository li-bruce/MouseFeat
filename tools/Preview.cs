// Run in PowerShell at the repository root. Uses only .NET Framework 4.8.
// $fx = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
// $pets = Get-ChildItem pets\*.pet.json | ForEach-Object { "/resource:$($_.FullName),$($_.Name)" }
// & "$fx\csc.exe" /nologo /optimize+ /platform:x64 /codepage:65001 /out:build\Preview.exe /r:System.Xaml.dll /r:System.Web.Extensions.dll /r:System.IO.Compression.dll "/r:$fx\WPF\WindowsBase.dll" "/r:$fx\WPF\PresentationCore.dll" @pets src\Animation\*.cs src\Packs\Packs.cs src\Packs\Sticker.cs tools\Preview.cs
// .\build\Preview.exe
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    // This is an offline replay of one synthetic pointer trace. Both rows use the
    // desktop motion controller and renderer, including the ZIP animation player.
    internal static class Preview
    {
        // Five full periods of the cat's tail swing, within one GIF tick.
        const int Width = 720, Row = 270, Frames = 299;
        const int Delay = 3;  // GIF units of 1/100 s
        const int Click = 47, ClickAgain = 62, Wheel = 81, PickUp = 216;
        const float Scale = 2.04f;
        static readonly Color Ink = Color.FromArgb(31, 50, 58);

        static double Ease(double frame, int from, int to)
        {
            double u = Math.Min(1, Math.Max(0, (frame - from) / (to - from)));
            return u * u * (3 - 2 * u);
        }

        static double PointerX(double frame)
        {
            return 408 + 198 * Ease(frame, 5, 43)
                - 416 * Ease(frame, 105, 143) + 218 * Ease(frame, PickUp, 249);
        }

        static void Cursor(Graphics g, float x, float y, int i)
        {
            GraphicsState save = g.Save();
            g.TranslateTransform(x, y);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            int age = i - (i >= PickUp ? PickUp : i >= ClickAgain ? ClickAgain : Click);
            if (age >= 0 && age < 12)
            {
                float r = 8 + age * 2.4f;
                using (var ripple = new Pen(Color.FromArgb(220 - 19 * age, 245, 120, 49), 3.2f))
                    g.DrawEllipse(ripple, -r, -r, 2*r, 2*r);
            }
            var arrow = new [] { new Point(0,0), new Point(3,26), new Point(9,20),
                new Point(15,31), new Point(20,28), new Point(14,17), new Point(23,16) };
            using (var edge = new Pen(Color.White, 4f) { LineJoin = LineJoin.Round })
            using (var fill = new SolidBrush(i >= PickUp && i < 249 ? Color.FromArgb(236, 110, 55) : Ink))
            {
                g.DrawPolygon(edge, arrow);
                g.FillPolygon(fill, arrow);
            }
            g.Restore(save);
        }

        static void Paint(Graphics g, Bitmap bg, Artwork cat, Artwork bird, Pose p, int i)
        {
            g.DrawImageUnscaled(bg, 0, 0);
            for (int line = 0; line < 2; line++)
            {
                // Pan the view with the turn so the full tail remains on screen.
                float offset = line * Row + 26 + (float)(.8 * (120 - p.Y) +
                    25 * Math.Sin(p.Spine) + 13 * Math.Sin(p.Tail));
                (line == 0 ? cat : bird).Draw(g, p, (float)p.X, (float)p.Y + offset, true);
                Cursor(g, (float)PointerX(i), 120 + offset, i);
            }
        }

        static Bitmap Backdrop()
        {
            Bitmap bg = new Bitmap(Width, 2 * Row);
            using (Graphics g = Graphics.FromImage(bg))
            using (var field = new SolidBrush(Color.FromArgb(255, 242, 220)))
            using (var name = new Font("Microsoft YaHei", 20, FontStyle.Bold, GraphicsUnit.Pixel))
            using (var tag = new Font("Microsoft YaHei", 15, GraphicsUnit.Pixel))
            using (var main = new SolidBrush(Ink))
            using (var sub = new SolidBrush(Color.FromArgb(80, 97, 102)))
            {
                g.Clear(Color.FromArgb(216, 242, 233));
                g.FillRectangle(field, 0, Row, Width, Row);
                g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
                g.DrawString("墨团", name, main, 20, 15);
                g.DrawString("内置黑猫", tag, sub, 71, 20);
                g.DrawString("蓝羽", name, main, 20, 15 + Row);
                g.DrawString("导入逐帧动画", tag, sub, 71, 20 + Row);
            }
            return bg;
        }

        // Match each unique color to the frame palette once, without adding
        // animated dither noise to the two solid backgrounds.
        static void Encode(BinaryWriter file, Bitmap frame, bool first)
        {
            var bounds = new Rectangle(0, 0, Width, 2 * Row);
            BitmapData bits = frame.LockBits(bounds, ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb);
            try
            {
                BitmapSource source = BitmapSource.Create(Width, Row * 2, 96, 96,
                    System.Windows.Media.PixelFormats.Bgr32, null, bits.Scan0, bits.Stride * Row * 2, bits.Stride);
                var colors = new BitmapPalette(source, 252).Colors;
                using (var indexed = new Bitmap(Width, 2 * Row, PixelFormat.Format8bppIndexed))
                {
                    var pal = indexed.Palette;
                    Color[] table = pal.Entries;
                    table[0] = Color.FromArgb(216, 242, 233);
                    table[1] = Color.FromArgb(255, 242, 220);
                    table[2] = Ink;
                    table[3] = Color.White;
                    for (int k = 0; k < colors.Count; k++)
                        table[k + 4] = Color.FromArgb(colors[k].R, colors[k].G, colors[k].B);
                    indexed.Palette = pal;
                    int[] input = new int[Width * 2 * Row];
                    byte[] output = new byte[input.Length];
                    System.Runtime.InteropServices.Marshal.Copy(bits.Scan0, input, 0, input.Length);
                    var lookup = new Dictionary<int, byte>();
                    for (int k = 0; k < input.Length; k++)
                    {
                        if (k != 0 && input[k - 1] == input[k]) { output[k] = output[k - 1]; continue; }
                        if (lookup.TryGetValue(input[k], out output[k])) continue;
                        Color c = Color.FromArgb(input[k]);
                        int distance = int.MaxValue;
                        for (int l = 0; l < colors.Count + 4; l++)
                        {
                            int r = c.R - table[l].R, g = c.G - table[l].G, b = c.B - table[l].B;
                            int d = r*r + g*g + b*b;
                            if (d >= distance) continue;
                            distance = d;
                            output[k] = (byte)l;
                            if (d == 0) break;
                        }
                        lookup.Add(input[k], output[k]);
                    }
                    var target = indexed.LockBits(bounds, ImageLockMode.WriteOnly, PixelFormat.Format8bppIndexed);
                    System.Runtime.InteropServices.Marshal.Copy(output, 0, target.Scan0, output.Length);
                    indexed.UnlockBits(target);
                    AppendFrame(file, indexed, first);
                }
            }
            finally { frame.UnlockBits(bits); }
        }

        // GDI+ supplies the compressed image data. Promote each image's
        // palette to a local table and write explicit timing in GIF89a.
        static void AppendFrame(BinaryWriter file, Bitmap frame, bool first)
        {
            using (var encoded = new MemoryStream())
            {
                frame.Save(encoded, ImageFormat.Gif);
                byte[] gif = encoded.ToArray();
                if (first)
                {
                    file.Write(System.Text.Encoding.ASCII.GetBytes("GIF89a"));
                    file.Write((ushort)Width);
                    file.Write((ushort)(2 * Row));
                    file.Write(new byte[] { 0x70, 0, 0 });
                    file.Write(new byte[] { 0x21, 0xff, 11 });
                    file.Write(System.Text.Encoding.ASCII.GetBytes("NETSCAPE2.0"));
                    file.Write(new byte[] { 3, 1, 0, 0, 0 });
                }
                int paletteLength = 3 * (2 << (gif[10] & 7));
                int p = 13 + paletteLength;
                while (gif[p] == 0x21)
                {
                    p += 2;
                    while (gif[p] != 0) p += gif[p] + 1;
                    p++;
                }
                if (gif[p] != 0x2c || (gif[10] & 128) == 0 || (gif[p + 9] & 128) != 0)
                    throw new InvalidDataException("Unexpected GIF frame format");
                file.Write(new byte[] { 0x21, 0xf9, 4, 4, Delay, 0, 0, 0 });
                file.Write(gif, p, 9);
                file.Write((byte)(0x80 | (gif[p + 9] & 64) | (gif[10] & 7)));
                file.Write(gif, 13, paletteLength);
                file.Write(gif, p + 10, gif.Length - p - 11);
            }
        }

        [STAThread]
        static void Main()
        {
            using (var file = new BinaryWriter(File.Create("docs/preview.gif")))
            using (var frame = new Bitmap(Width, Row * 2, PixelFormat.Format32bppRgb))
            using (var bg = Backdrop())
            using (var g = Graphics.FromImage(frame))
            using (var cat = new Artwork(Packs.BuiltIns()[0]))
            using (var bird = new Artwork(Packs.FromZip("examples/蓝羽.zip")))
            {
                var bounds = new RectangleF(-500, -500, Width + 1000, Row + 1000);
                var opt = new Options { Size = 200, Distance = 14 };
                var motion = new Motion();
                Pose p = new Pose();
                // Warm up on the final movement so the loop has no initial pose snap.
                for (int index = -105; index < Frames; index++)
                {
                    int i = (index + Frames) % Frames;
                    opt.Distance = 14 + (int)(22 * (Ease(i, 151, 173) - Ease(i, 213, 225)));
                    for (int j = 3; j >= 0; j--)
                    {
                        bool tap = (i == Click || i == ClickAgain || i == PickUp) && j == 0;
                        p = motion.Advance(PointerX(i - .25 * j), 120, bounds, Delay / 400.0, Scale, opt,
                            tap ? 1 : 0, i == Wheel && j == 0 ? 1 : 0, i >= PickUp && i < 249,
                            i >= 158 && i < PickUp);
                    }
                    if (index < 0) continue;
                    Paint(g, bg, cat, bird, p, i);
                    g.Flush(FlushIntention.Sync);
                    Encode(file, frame, index == 0);
                }
                file.Write((byte)0x3b);
            }
        }
    }
}
