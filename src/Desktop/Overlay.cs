using System;
using System.Diagnostics;
using System.Drawing;
using System.Threading;

namespace MouseFeat
{
    // Coordinates and Bounds are physical screen pixels, including negative origins.
    internal struct PointerFrame
    {
        public double Seconds, Delta;
        public int X, Y, Wheel, Clicks;
        public bool Left, Right;
        public Rectangle Bounds;
        public float DpiScale;
    }

    internal sealed class Overlay : IDisposable
    {
        private readonly Action<Graphics, PointF, PointerFrame> paint;
        private readonly Func<float, int> surfaceSize;
        private readonly Func<byte> opacity;
        private readonly Func<int> idleFloor;
        private readonly Thread thread;
        private volatile IntPtr handle;
        private volatile bool visible = true;
        private volatile bool stopping;
        private volatile int frameCount;
        private volatile Exception error;

        internal int FrameCount { get { return frameCount; } }
        internal Exception Error { get { return error; } }

        public Overlay(Action<Graphics, PointF, PointerFrame> paint, Func<int> surfaceSize)
            : this(paint, dpi => surfaceSize()) { }

        public Overlay(Action<Graphics, PointF, PointerFrame> paint, Func<float, int> surfaceSize)
            : this(paint, surfaceSize, null) { }

        public Overlay(Action<Graphics, PointF, PointerFrame> paint, Func<float, int> surfaceSize, Func<byte> opacity, Func<int> idleFloor=null)
        {
            this.paint = paint;
            this.surfaceSize = surfaceSize;
            this.opacity = opacity;
            this.idleFloor = idleFloor;
            thread = new Thread(RenderLoop) { Name = "MouseFeat overlay", IsBackground = true };
            thread.SetApartmentState(ApartmentState.STA);
        }

        public void Start() { thread.Start(); }

        public void SetVisible(bool value)
        {
            visible = value;
            NativeOverlay.Wake(handle);
        }

        public void Dispose()
        {
            stopping = true;
            NativeOverlay.Wake(handle);
            if (thread.IsAlive && Thread.CurrentThread != thread) thread.Join(1500);
        }

        private void RenderLoop()
        {
            try
            {
                using (var window = new NativeOverlay())
                using (var surface = new NativeSurface())
                using (var timer = new NativeFrameTimer())
                {
                    handle = window.Handle;
                    var clock = Stopwatch.StartNew();
                    var last = new PointerFrame();
                    double next = 0, lastActivity = 0;
                    bool running = false;
                    while (!stopping && window.Pump())
                    {
                        if (!visible)
                        {
                            if (running) window.Hide();
                            running = false;
                            if (!visible && !stopping) timer.WaitForMessage();
                            continue;
                        }

                        double now = clock.Elapsed.TotalSeconds;
                        bool idle = now - lastActivity >= 2;
                        if (running && idle && window.HasInput)
                        {
                            // Wake quickly but still cap rendering if the cursor is trapped
                            // at a screen edge while raw motion reports keep arriving.
                            next = Math.Min(next, last.Seconds + 1.0 / window.RefreshRate);
                            idle = false;
                        }
                        if (running && now < next)
                        {
                            timer.Wait(next - now, idle);
                            continue;
                        }

                        PointerFrame frame;
                        if (!window.Sample(out frame))
                        {
                            // The input desktop can be unavailable during a lock or UAC prompt.
                            if (running) window.Hide();
                            running = false;
                            timer.Wait(0.25, false);
                            continue;
                        }
                        frame.Seconds = now;
                        frame.Delta = running ? now - last.Seconds : 1.0 / window.RefreshRate;
                        if (!running || frame.X != last.X || frame.Y != last.Y ||
                            frame.Clicks != 0 || frame.Wheel != 0 ||
                            frame.Left != last.Left || frame.Right != last.Right)
                            lastActivity = now;

                        int size = Math.Max(64, Math.Min(1536, surfaceSize(frame.DpiScale)));
                        surface.Draw(window.Handle, size, frame, paint, opacity);
                        if (!running) window.Show();
                        running = true;
                        last = frame;
                        frameCount++;

                        // Follow this monitor's cadence, not the cost of the last draw.
                        // Idle waits are interruptible by the very first mouse packet.
                        double quiet = now - lastActivity;
                        double hz = quiet > 10 ? 15 : quiet >= 2 ? 30 : window.RefreshRate;
                        if(idleFloor!=null && quiet>=2)
                            hz=Math.Min(window.RefreshRate,Math.Max(hz,idleFloor()));
                        double period = 1.0 / hz;
                        if (next > now || next + period <= now) next = now;
                        next += period;
                    }
                }
            }
            catch (Exception ex) { error = ex; }
            finally { handle = IntPtr.Zero; }
        }
    }
}
