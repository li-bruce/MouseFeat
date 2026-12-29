using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

namespace MouseFeat
{
    internal static class SleepChecks
    {
        [DllImport("user32.dll")]
        static extern int GetGuiResources(IntPtr process, int flags);

        static void Paint(Graphics g, Artwork art, Pose p, float x, float y, bool outline)
        {
            g.Clear(Color.Transparent);
            art.Draw(g, p, x, y, outline);
            g.Flush(FlushIntention.Sync);
        }

        // Replay the subpixel geometry that made GDI+ reject the shrinking
        // tail and the much shorter brush tip at 125% display scaling.
        static void FailingFrame(Graphics g, Pet pet, double time, double nap)
        {
            using (var art = new Artwork(pet))
            {
                var p = Pose.Portrait(time, 1.25f);
                p.Spine = p.Tail = .55;
                p.Blink = p.Nap = nap;
                Paint(g, art, p, 197.914185f, 217.29213f, true);
            }
        }

        static int Cycle(Graphics g, Pet pet, int hz, int direction, float scale, bool outline)
        {
            var motion = new Motion();
            var options = new Options { Sleep = 3 };
            var bounds = new RectangleF(0, 0, 1920, 1080);
            double angle = direction * Math.PI / 4, dt = 1.0 / hz;
            int frames = 0;
            using (var art = new Artwork(pet))
            {
                // Move for one second, rest for six and wake with a click.
                for (int i = 0; i <= 7 * hz + hz / 2; i++)
                {
                    double distance = 400 * Math.Min(1, i * dt);
                    double x = 960 + distance * Math.Cos(angle);
                    double y = 540 + distance * Math.Sin(angle);
                    var p = motion.Advance(x, y, bounds, dt, scale, options, i == 7 * hz ? 1 : 0, 0, false, false);
                    if (i == 7 * hz - 1) Checks.Require(p.Nap > .999, "pet did not reach deep sleep");
                    if (i == 7 * hz + hz / 2) Checks.Require(p.Nap < .001, "pet did not wake");
                    if (i < 4 * hz - 1) continue; // Skip drawing the setup, keep every transition frame.
                    Paint(g, art, p, 248 + (float)(p.X - x), 248 + (float)(p.Y - y), outline);
                    frames++;
                }
            }
            return frames;
        }

        public static void Run(bool soak)
        {
            var pets = Packs.BuiltIns();
            using (var image = new Bitmap(496, 496, PixelFormat.Format32bppPArgb))
            using (var g = Graphics.FromImage(image))
            {
                FailingFrame(g, pets[1], 13.433333333333291, .99716770138813526);
                FailingFrame(g, pets[0], 13.63333333333329, .9987273661986602);
                int frames = 2;
                for (int i = 0; i < 2; i++) frames += Cycle(g, pets[i], 30, 0, 1.25f, true);
                Console.WriteLine("PASS sleep and wake rendering, cat and fox ({0} frames)", frames);
                if (!soak) return;

                using (var process = Process.GetCurrentProcess())
                {
                    var timer = Stopwatch.StartNew();
                    int startGdi = GetGuiResources(process.Handle, 0), peakGdi = startGdi;
                    long startBytes = process.PrivateMemorySize64, peakBytes = startBytes;
                    int[] rates = { 15, 60, 120, 144 };
                    float[] scales = { 1.25f, .6f, 1f, 2f };
                    int cycles = 0;
                    frames = 0;
                    for (int i = 0; i < 96 && timer.Elapsed.TotalSeconds < 45; i++)
                    {
                        int direction = i / 3 % 8, pass = i / 24;
                        frames += Cycle(g, pets[i % 3], rates[(direction + pass) % 4],
                            direction, scales[(direction / 2 + pass) % 4], i % 2 == 0);
                        cycles++;
                        process.Refresh();
                        peakGdi = Math.Max(peakGdi, GetGuiResources(process.Handle, 0));
                        peakBytes = Math.Max(peakBytes, process.PrivateMemorySize64);
                        Checks.Require(peakGdi - startGdi <= 8, "sleep rendering leaked GDI objects");
                        Checks.Require(peakBytes - startBytes < 64L * 1024 * 1024, "sleep rendering memory growth exceeded 64 MiB");
                    }
                    Checks.Require(cycles >= 12, "insufficient sleep rendering cycles");
                    Console.WriteLine("PASS sleep soak: {0} cycles, {1} frames in {2:F1}s, GDI baseline/peak {3}/{4}, private MiB baseline/peak {5:F1}/{6:F1}",
                        cycles, frames, timer.Elapsed.TotalSeconds, startGdi, peakGdi, startBytes / 1048576.0, peakBytes / 1048576.0);
                }
            }
        }

        // Reproduce default 12-second sleep at the real desktop timer cadence. Keep
        // the submitted surface invisible, and never move the system pointer.
        public static void Desktop()
        {
            var motion=new Motion();
            var guard=new CursorGuard();
            var options=new Options();
            var bounds=new Rectangle(0,0,1920,1080);
            bool slept=false, awake=false;
            int frames=0, floor=0;
            using(var art=new Artwork(Packs.BuiltIns()[1]))
            using(var done=new System.Threading.ManualResetEvent(false))
            using(var overlay=new Overlay((g,origin,f)=>{
                f.X=960; f.Y=540;
                if(f.Seconds>=16.3) f.X=860;
                var p=motion.Advance(f.X,f.Y,bounds,f.Delta,1.25f,options,0,0,false,false);
                floor=p.Nap>.01 && p.Nap<.98 ? 60 : 0;
                art.Draw(g,p,248+(float)(p.X-f.X),248+(float)(p.Y-f.Y),true);
                guard.Protect(g,new PointF(f.X-248,f.Y-248),f,p);
                frames++;
                if(p.Nap>.9999) slept=true;
                if(slept && p.Nap<.001) awake=true;
                if(f.Seconds>=17.5) done.Set();
            },dpi=>496,()=>0,()=>floor))
            {
                overlay.Start();
                var timeout=Stopwatch.StartNew();
                while(!done.WaitOne(100) && overlay.Error==null && timeout.Elapsed.TotalSeconds<25) {}
                if(overlay.Error!=null) throw overlay.Error;
                Checks.Require(done.WaitOne(0) && slept && awake,"desktop fox sleep and wake");
                Console.WriteLine("PASS real-time fox sleep and wake, {0} layered frames in 17.5s",frames);
            }
        }
    }
}
