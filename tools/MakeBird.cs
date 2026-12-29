// Rebuild from the repository root with .NET Framework 4.8:
// & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /r:System.IO.Compression.dll /out:build\MakeBird.exe tools\MakeBird.cs
// .\build\MakeBird.exe
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Text;

static class MakeBird
{
    const string Name = "\u84dd\u7fbd";
    const int Cell = 128, Sampling = 3;
    const int Ink = 0x182e56, Blue = 0x2477d6, Sun = 0xffd553, White = 0xffffff;
    const float Tau = (float)(Math.PI * 2);

    sealed class Strip
    {
        public readonly string Key;
        public readonly int Frames, Fps;
        public Strip(string key, int frames, int fps)
        {
            Key = key;
            Frames = frames;
            Fps = fps;
        }
    }
    static readonly Strip[] Strips = {
        new Strip("idle", 8, 8), new Strip("walk", 12, 16),
        new Strip("run", 8, 20), new Strip("click", 6, 20),
        new Strip("drag", 6, 12), new Strip("roll", 12, 24),
        new Strip("dizzy", 10, 10), new Strip("sleep", 8, 6)
    };

    static float Sin(float t) { return (float)Math.Sin(t); }
    static float Cos(float t) { return (float)Math.Cos(t); }
    static Color Paint(int rgb) { return Color.FromArgb(unchecked((int)0xff000000) | rgb); }
    static Pen Outline(int rgb, float width)
    {
        return new Pen(Paint(rgb), width) {
            StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round
        };
    }

    static void Oval(Graphics g, int rgb, float x, float y, float rx, float ry, float width = 0)
    {
        using (Brush b = new SolidBrush(Paint(rgb)))
            g.FillEllipse(b, x - rx, y - ry, rx * 2, ry * 2);
        if (width > 0)
            using (Pen p = Outline(Ink, width))
                g.DrawEllipse(p, x - rx, y - ry, rx * 2, ry * 2);
    }

    // A chain of cubic Bezier segments. Each triple after the start point
    // supplies the two control points and the end point of one segment.
    static GraphicsPath PathOf(float[] xy)
    {
        GraphicsPath path = new GraphicsPath();
        for (int i = 2; i < xy.Length; i += 6)
            path.AddBezier(xy[i - 2], xy[i - 1], xy[i], xy[i + 1], xy[i + 2], xy[i + 3], xy[i + 4], xy[i + 5]);
        return path;
    }
    static void Curve(Graphics g, int rgb, float width, params float[] xy)
    {
        using (GraphicsPath shape = PathOf(xy))
        using (Pen p = Outline(rgb, width))
            g.DrawPath(p, shape);
    }
    static void Shape(Graphics g, int top, int bottom, float width, params float[] xy)
    {
        using (GraphicsPath shape = PathOf(xy))
        {
            shape.CloseFigure();
            RectangleF bounds = shape.GetBounds();
            bounds.Inflate(1, 1);
            using (Brush brush = new LinearGradientBrush(bounds, Paint(top), Paint(bottom), 90))
                g.FillPath(brush, shape);
            if (width > 0)
                using (Pen pen = Outline(Ink, width)) g.DrawPath(pen, shape);
        }
    }

    static void Spark(Graphics g, float x, float y, float radius)
    {
        GraphicsState s = g.Save();
        g.TranslateTransform(x, y);
        g.ScaleTransform(radius / 6, radius / 6);
        Shape(g, 0xfff9a9, 0xffbf22, 1.55f, 0,-7, 1,-2,2,-1,6,0,
            2,1,1,2,0,7, -1,2,-2,1,-6,0, -2,-1,-1,-2,0,-7);
        g.Restore(s);
    }

    static void Wing(Graphics g, float angle, bool far, float length)
    {
        GraphicsState s = g.Save();
        g.TranslateTransform(far ? 20 : -18, 8);
        g.ScaleTransform(far ? -.91f : 1, 1);
        g.RotateTransform(angle);
        g.ScaleTransform(length, 1);
        Shape(g, far ? 0x349cfa : 0x50caff, 0x235bc1, 2.6f,
            6,2, 6,-10,-7,-11,-18,-9,
            -29,-7,-39,-16,-39,-7, -39,-3,-36,1,-31,2,
            -34,8,-25,10,-20,9, -20,16,1,15,6,2);
        Curve(g, 0x1867bf, 2, -31,2,-28,3,-25,3,-22,2);
        Curve(g, 0x1867bf, 2, -20,9,-17,9,-15,8,-13,7);
        if (!far)
        {
            Curve(g, 0xa2eeff, 2.2f, -20,-5,-15,-4,-12,-7,-7,-5);
            Oval(g, 0x9fdaff, -23.5f, -5.5f, 1.1f, 1.1f);
        }
        g.Restore(s);
    }

    static void ScarfEnd(Graphics g, float breeze)
    {
        GraphicsState s = g.Save();
        g.TranslateTransform(-19, 6);
        g.RotateTransform(breeze);
        Shape(g, Sun, 0xfb882f, 2.35f,
            0,-6, -11,-10,-17,-1,-34,-9, -35,-6,-32,-2,-29,0,
            -31,2,-33,5,-33,6, -21,11,-9,3,0,7);
        Curve(g, 0xfff5ac, 3.3f, -25,-4,-23,-2,-23,2,-25,5);
        g.Restore(s);
    }

    static void Eye(Graphics g, float x, float y, float open, bool dizzy, bool happy)
    {
        GraphicsState s = g.Save();
        g.TranslateTransform(x, y);
        if (dizzy)
        {
            Curve(g, Ink, 2.4f, -6,-1, -5,-8,6,-7,6,0,
                6,7,-4,7,-3,0, -3,-3,2,-3,1,1);
        }
        else if (open < .25f)
        {
            float bow = happy ? -4 : 3.3f;
            Curve(g, Ink, 2.65f, -5,0,-3,bow,3,bow,5,0);
        }
        else
        {
            g.ScaleTransform(1, open);
            Oval(g, Ink, 0, 0, 5.8f, 7.4f);
            Oval(g, 0x4763a0, 0, 3.4f, 3.7f, 2.45f);
            Oval(g, White, 1.65f, -2.9f, 2.36f, 2.36f);
            Oval(g, 0xcdf8ff, -1.7f, 2.2f, 1.02f, 1.02f);
        }
        g.Restore(s);
    }

    static void Bird(Graphics g, string a, float t, int i)
    {
        bool dash = a == "run", tug = a == "drag", wheel = a == "roll";
        bool dizzy = a == "dizzy", sleep = a == "sleep", peck = a == "click";
        bool fly = dash || a == "walk" || tug;
        float wave = Sin(t), beat = Cos(t);
        float strike = peck ? new float[] { 0,-.22f,.45f,1,.55f,.1f }[i] : 0;
        float lift = fly ? (dash ? 1.6f : 3.3f) * Sin(t - .7f) : 0;
        float pitch = fly ? (dash ? 18 : 4) + 3 * wave : 0;
        float x = 0, y = 0, sx = 1, sy = 1;
        float flap = fly ? 1 + (dash ? 43 : 68) * beat : -49 + 3 * wave;
        float breeze = fly ? 7 + 12 * Sin(t - .5f) : 4 + 6 * wave;
        float eye = a == "idle" && i == 5 ? 0 : 1;
        if (fly)
        {
            sy = dash ? .88f : 1;
            y = lift;
        }
        else
        {
            sy = 1 + .035f * wave;
            sx = 1 - .018f * wave;
            y = -1.3f * wave;
        }
        if (peck)
        {
            x = 11 * strike;
            y = 3 * strike;
            sy -= .1f * strike;
            pitch = 25 * strike;
            flap += 98 * strike;
            breeze += 45 * strike;
            if (i == 3 || i == 4) eye = 0;
        }
        if (dash)
        {
            for (int k = 0; k < 3; k++)
            {
                float yy = 46 + 17 * k;
                float xx = 13 + 5 * Cos(t + k);
                Curve(g, 0x59c8ff, 2.7f, xx,yy,xx+2,yy,xx+8,yy,xx+15,yy);
            }
        }
        if (tug)
        {
            y -= 11;
            pitch = 6 * wave;
            sx = sy = .9f;
            Gift(g, Sin(t - .4f), lift);
        }
        if (wheel)
        {
            pitch = 360 * t / Tau;
            flap = -33 + 14 * wave;
            breeze = 4;
            sx = sy = .89f;
            eye = 0;
            Spark(g, 64 + 49 * Cos(-t), 64 + 49 * Sin(-t), 4.7f);
            Spark(g, 64 - 47 * Cos(-t), 64 - 47 * Sin(-t), 3);
        }
        if (dizzy)
        {
            x = 5 * wave;
            pitch = 13 * wave;
            y = 6 + 2 * Cos(2 * t);
            flap = -54 + 10 * beat;
            sx = sy = .94f;
        }
        if (sleep)
        {
            x = 3;
            sy = .78f + .03f * wave;
            sx = 1.08f - .02f * wave;
            y = 10 - 1.1f * wave;
            eye = 0;
            flap = -30;
        }

        GraphicsState body = g.Save();
        g.TranslateTransform(64 + x, 64 + y);
        g.RotateTransform(pitch);
        g.ScaleTransform(sx, sy);
        if (fly) Wing(g, flap + 4, true, dash ? .68f : .81f);
        GraphicsState tail = g.Save();
        g.TranslateTransform(-23, 19);
        g.RotateTransform((dash ? 45 : 13) + 5 * Sin(t + 1));
        Shape(g, 0x41bbff, 0x205bc8, 2.5f, 0,6, -10,17,-27,15,-26,7,
            -26,3,-20,3,-17,2, -25,-4,-19,-9,-12,-7, -4,-4,0,-3,0,6);
        g.Restore(tail);
        ScarfEnd(g, breeze);
        if (!sleep)
        {
            for (int side = -1; side <= 1; side += 2)
            {
                GraphicsState foot = g.Save();
                g.TranslateTransform(side * 12 + 2, 32 + (fly ? side * wave * 2 : 0));
                g.RotateTransform(fly ? 38 + side * wave * 19 : 0);
                Oval(g, 0xffae3d, 0, 2, 8, 4.4f, 2.4f);
                g.Restore(foot);
            }
        }

        // Round body, snowy breast, short collar and knot.
        Oval(g, Blue, 0, 8, 33.5f, 27, 2.7f);
        Oval(g, 0xc6eeff, 5, 13, 26.1f, 20);
        Oval(g, 0xf6fdff, 8, 11, 23, 18);
        Shape(g, 0xffeb71, 0xffa731, 2.4f,
            -29,1, -32,17,15,26,31,13, 34,10,35,3,31,-1,
            16,4,-12,0,-29,1);
        Curve(g, 0xfff897, 2, 3,14, 11,15,17,14,21,13);
        Oval(g, Sun, -23, 7, 6, 6, 2);

        // Shift the head independently for the lunge, breathing and sleep.
        GraphicsState head = g.Save();
        g.TranslateTransform(2 + strike * 2, (sleep ? 6 : 0) + .65f * Sin(t - .6f));
        g.RotateTransform(sleep ? 10 : (dizzy ? 6 * wave : 1.7f * Sin(t + .3f)));
        Shape(g, 0x60d9ff, 0x2282ef, 2.85f,
            -34,-8, -34,-23,-23,-32,-13,-34,
            -23,-42,-13,-46,-5,-39, -4,-50,7,-45,6,-36,
            22,-35,33,-23,34,-8, 37,7,18,14,2,13,
            -17,13,-36,7,-34,-8);
        Shape(g, 0xe2f9ff, White, 0, -20,-1,
            -20,-12,-8,-21,4,-14, 8,-12,10,-12,13,-15,
            22,-23,33,-15,32,-6, 33,5,20,11,4,11,
            -10,11,-20,6,-20,-1);
        Curve(g, 0xb2ecff, 2.5f, -23,-21,-21,-25,-17,-27,-14,-28);
        Oval(g, 0xff9caa, -11, 1.8f, 5.7f, 3.1f);
        Oval(g, 0xff9caa, 26.5f, 1.1f, 4.2f, 2.6f);
        Eye(g, -4, -6.2f, eye, dizzy, wheel || peck);
        Eye(g, 21, -6.8f, eye, dizzy, wheel || peck);
        // A little orange bill. The lower mandible opens while chirping.
        float gap = peck ? strike * 4.5f : (tug ? 2 : 0);
        Shape(g, 0xff9d35, 0xfa6c25, 1.8f, 6,0,
            8,8+gap,15,8+gap,17,0, 15,-2,9,-2,6,0);
        Shape(g, 0xffef82, 0xffb92d, 1.9f, 5,0,
            7,-5,14,-6,18,-1, 20,2,8,3,5,0);
        g.Restore(head);
        Wing(g, flap, false, fly || peck ? .87f : .69f);
        g.Restore(body);

        if (dizzy)
        {
            for (int k = 0; k < 3; k++)
            {
                float u = t + Tau * k / 3;
                Spark(g, 64 + 35 * Cos(u), 20 + 7 * Sin(u), 5 + Sin(u));
            }
        }
        if (peck && i >= 2 && i <= 4)
        {
            Spark(g, 108 + (i - 2) * 3, 53 - (i - 2) * 4, i == 3 ? 6 : 4);
            Spark(g, 114, 70 - (i - 2) * 2, 3.5f);
        }
        if (sleep)
        {
            for (int k = 0; k < 2; k++)
            {
                float u = (i / 8f + k * .5f) % 1;
                float zz = 2 + 5 * Sin(u * Tau * .5f);
                float zx = 89 + 20 * u, zy = 42 - 28 * u;
                using (Pen p = Outline(0x2559ae, zz * .5f))
                    g.DrawLines(p, new [] { new PointF(zx-zz,zy-zz), new PointF(zx+zz*.7f,zy-zz),
                        new PointF(zx-zz*.8f,zy+zz), new PointF(zx+zz,zy+zz) });
            }
        }
    }

    static void Gift(Graphics g, float swing, float lift)
    {
        GraphicsState s = g.Save();
        g.TranslateTransform(65, 82 + lift);
        g.RotateTransform(12 * swing);
        Curve(g, Ink, 2.5f, -9,-4, -6,1,-4,3,0,8, 3,3,6,1,10,-4);
        Shape(g, 0xff8fbc, 0xf14479, 2.25f, -13,11,
            -13,7,-11,7,-8,7, 11,7,13,5,13,11, 13,27,15,27,10,27,
            -12,27,-13,29,-13,23, -13,18,-13,14,-13,11);
        Curve(g, Ink, 2, -13,14,-6,14,6,14,13,14);
        Curve(g, Sun, 4.3f, 0,9,0,15,0,19,0,24.5f);
        Oval(g, Sun, -4, 6, 4.4f, 3.3f, 1.8f);
        Oval(g, Sun, 4, 6, 4.4f, 3.3f, 1.8f);
        g.Restore(s);
    }

    static void Render(Strip strip, string file)
    {
        using (Bitmap atlas = new Bitmap(Cell * strip.Frames, Cell, PixelFormat.Format32bppArgb))
        using (Bitmap tile = new Bitmap(Cell * Sampling, Cell * Sampling, PixelFormat.Format32bppPArgb))
        {
            using (Graphics page = Graphics.FromImage(atlas))
            using (Graphics g = Graphics.FromImage(tile))
            {
                page.InterpolationMode = InterpolationMode.HighQualityBicubic;
                page.PixelOffsetMode = PixelOffsetMode.HighQuality;
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.ScaleTransform(Sampling, Sampling);
                for (int i = 0; i < strip.Frames; i++)
                {
                    g.Clear(Color.Transparent);
                    Bird(g, strip.Key, Tau * i / strip.Frames, i);
                    page.DrawImage(tile, new Rectangle(i * Cell, 0, Cell, Cell));
                }
            }
            int margin = Cell;
            for (int x = 0; x < atlas.Width; x++)
                for (int y = 0; y < Cell; y++)
                    if (atlas.GetPixel(x, y).A > 0)
                        margin = Math.Min(margin, Math.Min(Math.Min(x % Cell, Cell - 1 - x % Cell),
                                                          Math.Min(y, Cell - 1 - y)));
            Console.WriteLine("{0}: {1} frames, min margin {2} px", strip.Key, strip.Frames, margin);
            if (margin < 3 || margin == Cell) throw new InvalidDataException("Check " + strip.Key);
            atlas.Save(file, ImageFormat.Png);
        }
    }

    static void Main()
    {
        string directory = Path.Combine("examples", Name);
        Directory.CreateDirectory(directory);
        StringBuilder json = new StringBuilder("{\n  \"version\": 1,\n  \"name\": \"" + Name +
            "\",\n  \"cell\": 128,\n  \"size\": 58,\n  \"anchor\": [0.5, 0.5],\n" +
            "  \"facing\": \"right\",\n  \"fps\": 12,\n  \"actions\": {\n");
        foreach (Strip strip in Strips)
        {
            Render(strip, Path.Combine(directory, strip.Key + ".png"));
            if (strip != Strips[0]) json.Append(",\n");
            json.Append("    \"").Append(strip.Key).Append("\": {\"fps\": ").Append(strip.Fps).Append("}");
        }
        File.WriteAllText(Path.Combine(directory, "pet.json"), json.Append("\n  }\n}\n").ToString(), new UTF8Encoding(false));
        using (ZipArchive zip = new ZipArchive(File.Create(directory + ".zip"), ZipArchiveMode.Create))
        {
            Add(zip, directory, "pet.json");
            foreach (Strip strip in Strips) Add(zip, directory, strip.Key + ".png");
        }
    }
    static void Add(ZipArchive zip, string dir, string file)
    {
        ZipArchiveEntry entry = zip.CreateEntry(file);
        entry.LastWriteTime = new DateTimeOffset(2026, 1, 1, 0, 0, 0, TimeSpan.Zero);
        using (Stream input = File.OpenRead(Path.Combine(dir, file)))
        using (Stream output = entry.Open()) input.CopyTo(output);
    }
}
