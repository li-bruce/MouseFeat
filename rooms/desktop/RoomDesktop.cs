// Independent, opt-in room client. No resident, pointer hooks or desktop capture.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

// Populated by JavaScriptSerializer.
#pragma warning disable 0649
class Pose {
    public string id, action;
    public int pet, actionTick;
    public double x, y, vx;
}
class Snapshot {
    public int tick;
    public Pose[] members;
}
class Seat {
    public string code, token;
    public Snapshot state;
}
#pragma warning restore 0649

// Cache one copy of each sprite sequence per coat, shared by all windows.
static class Sprites {
    static readonly Dictionary<string, BitmapSource[]> cache = new Dictionary<string, BitmapSource[]>();

    public static BitmapSource Frame(Pose p, double seconds) {
        string clip = p.action == "jump" ? "run" : p.action;
        int fps = clip == "walk" ? 32 : clip == "run" ? 40 : clip == "look" ? 10 : 8;
        if (fps == 8) clip = "idle";
        string key = clip + p.pet;
        BitmapSource[] frames;
        if (!cache.TryGetValue(key, out frames)) {
            using (var zip = new ZipArchive(Assembly.GetExecutingAssembly().GetManifestResourceStream("ink.zip")))
            using (var entry = zip.GetEntry(clip + ".png").Open())
            using (var stream = new MemoryStream()) {
                entry.CopyTo(stream);
                stream.Position = 0;
                var image = new BitmapImage();
                image.BeginInit();
                image.CacheOption = BitmapCacheOption.OnLoad;
                image.StreamSource = stream;
                image.EndInit();
                var bitmap = new FormatConvertedBitmap(image, PixelFormats.Bgra32, null, 0);
                int stride = bitmap.PixelWidth * 4;
                var pixels = new byte[stride * 128];
                bitmap.CopyPixels(pixels, stride, 0);
                // Change neutral fur, retaining highlights, eyes and alpha.
                if (p.pet != 0) for (int i = 0; i < pixels.Length; i += 4) {
                    int v = pixels[i+1];
                    if (v < 25 || v > 200 || Math.Abs(pixels[i]-v) > 32 || Math.Abs(pixels[i+2]-v) > 32) continue;
                    pixels[i] = (byte)(p.pet == 1 ? 32 + v / 2 : 105 + v / 2);
                    pixels[i+1] = (byte)(p.pet == 1 ? 72 + v / 2 : 130 + v / 2);
                    pixels[i+2] = (byte)(p.pet == 1 ? 146 + v / 2 : 150 + v / 2);
                }
                var sheet = BitmapSource.Create(bitmap.PixelWidth, 128, 96, 96, PixelFormats.Bgra32, null, pixels, stride);
                frames = new BitmapSource[bitmap.PixelWidth / 128];
                for (int i = 0; i < frames.Length; i++) {
                    frames[i] = new CroppedBitmap(sheet, new Int32Rect(i * 128, 0, 128, 128));
                    frames[i].Freeze();
                }
                cache[key] = frames;
            }
        }
        return frames[(int)(seconds * fps % frames.Length)];
    }
}

// A small layered window per member instead of a screen-sized render surface.
class Cat : Window {
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr w, int index);
    [DllImport("user32.dll")] static extern int SetWindowLong(IntPtr w, int index, int value);
    readonly Image image = new Image();
    readonly ScaleTransform facing = new ScaleTransform();
    public Pose pose;
    double x, y, fromX, fromY;

    public Cat(Pose first) {
        x = first.x; y = first.y;
        WindowStyle = WindowStyle.None;
        ResizeMode = ResizeMode.NoResize;
        AllowsTransparency = Topmost = true;
        Background = Brushes.Transparent;
        ShowActivated = ShowInTaskbar = Focusable = IsHitTestVisible = false;
        Width = Height = 92;
        image.RenderTransformOrigin = new Point(.5, .5);
        image.RenderTransform = facing;
        Content = image;
        SourceInitialized += delegate {
            var h = new WindowInteropHelper(this).Handle;
            // WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW.
            SetWindowLong(h, -20, GetWindowLong(h, -20) | 0x080000A0);
        };
    }

    public static Point Map(Rect area, double x, double y, double lift) {
        return new Point(area.Left + 16 + Math.Max(0, area.Width - 124) * x,
                         area.Top + 58 + Math.Max(0, area.Height - 166) * y - lift);
    }

    public void Update(Pose next, bool newTick) {
        if (pose == null || newTick) { fromX = x; fromY = y; }
        pose = next;
    }

    public void Draw(Rect area, double phase, double seconds) {
        // Interpolate one server tick behind, preserving a steady stride.
        // Repeated exponential easing on each packet creates four jerks per second.
        x = fromX + (pose.x - fromX) * phase;
        y = fromY + (pose.y - fromY) * phase;
        double lift = pose.action == "jump" ? 42 * Math.Sin(Math.PI * Math.Min(1, seconds)) : 0;
        Point origin = Map(area, x, y, lift);
        if (Left != Math.Round(origin.X)) Left = Math.Round(origin.X);
        if (Top != Math.Round(origin.Y)) Top = Math.Round(origin.Y);
        if (Math.Abs(pose.vx) > .009 && facing.ScaleX != Math.Sign(pose.vx))
            facing.ScaleX = Math.Sign(pose.vx);
        var frame = Sprites.Frame(pose, seconds);
        if (image.Source != frame) image.Source = frame;
        if (!IsVisible) Show();
    }
}

static class RoomDesktop {
    static readonly JavaScriptSerializer json = new JavaScriptSerializer();
    static readonly Stopwatch clock = Stopwatch.StartNew();
    static readonly Dictionary<string, Cat> cats = new Dictionary<string, Cat>();
    static double received;
    static int tick = -1;
    static volatile bool stop;

    static async Task<T> Request<T>(HttpClient http, string path, object body = null) {
        using (var response = await (body == null ? http.GetAsync(path) :
            http.PostAsync(path, new StringContent(json.Serialize(body), Encoding.UTF8, "application/json")))) {
            response.EnsureSuccessStatusCode();
            return json.Deserialize<T>(await response.Content.ReadAsStringAsync());
        }
    }

    static void Apply(Snapshot s, bool probe) {
        if (s == null || s.tick < tick || s.members == null || s.members.Length > 8) throw new InvalidDataException();
        var ids = new HashSet<string>();
        foreach (var p in s.members) {
            if (!(p.x >= 0 && p.x <= 1 && p.y >= 0 && p.y <= 1 && Math.Abs(p.vx) <= 1)
                || p.actionTick < 0 || p.actionTick > s.tick || String.IsNullOrEmpty(p.id)
                || p.pet < 0 || p.pet > 2 || !ids.Add(p.id)) throw new InvalidDataException();
            if (probe) {
                var a = new Rect(0, 0, 1280, 720);
                var pt = Cat.Map(a, p.x, p.y, 42);
                if (!a.Contains(new Rect(pt.X, pt.Y, 92, 92)) || Sprites.Frame(p, .25).PixelWidth != 128)
                    throw new InvalidDataException();
                continue;
            }
            if (!cats.ContainsKey(p.id)) cats.Add(p.id, new Cat(p));
            cats[p.id].Update(p, tick != s.tick);
        }
        foreach (string id in new List<string>(cats.Keys)) if (!ids.Contains(id)) {
            cats[id].Close(); cats.Remove(id);
        }
        if (tick != s.tick) received = clock.Elapsed.TotalSeconds;
        tick = s.tick;
        if (probe) Console.WriteLine("tick={0} members={1}", tick, ids.Count);
    }

    static void Render(object sender, EventArgs e) {
        double now = clock.Elapsed.TotalSeconds;
        Rect area = SystemParameters.WorkArea;
        double phase = Math.Min(1, (now - received) * 4);
        foreach (var cat in cats.Values)
            cat.Draw(area, phase, (tick - cat.pose.actionTick) / 4.0 + now - received);
    }

    static async Task Run(string[] args) {
        var server = new Uri(args[0]);
        string code = args[1].ToUpperInvariant();
        bool probe = args[4] == "1";
        if ((server.Scheme != "http" && server.Scheme != "https") || server.UserInfo.Length != 0 ||
            (code != "-" && !Regex.IsMatch(code, "^[A-Z0-9]{6}$"))) throw new ArgumentException();
        using (var http = new HttpClient(new HttpClientHandler { AllowAutoRedirect = false, UseCookies = false })) {
            http.BaseAddress = server;
            http.Timeout = TimeSpan.FromSeconds(4);
            http.MaxResponseContentBufferSize = 32768;
            var seat = await Request<Seat>(http, code == "-" ? "/api/rooms" : "/api/rooms/" + code + "/join",
                new { name = args[2], pet = int.Parse(args[3]) });
            if (!Regex.IsMatch(seat.code, "^[A-Z0-9]{6}$")) throw new InvalidDataException();
            var path = "/api/rooms/" + seat.code;
            http.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", seat.token);
            Console.WriteLine("Room {0}  |  J jump, L look, Ctrl+C to leave", seat.code);
            var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(125) };
            timer.Tick += Render;
            bool live = false;
            double nextCue = 0;
            try {
                Apply(seat.state, probe);
                if (!probe) Render(null, EventArgs.Empty);
                double deadline = clock.Elapsed.TotalSeconds;
                while (!stop) {
                    // Follow WPF's display clock only for moving sprites.
                    bool moving = false;
                    foreach (var cat in cats.Values) moving |= cat.pose.action != "idle";
                    if (moving && !live) {
                        timer.Stop();
                        CompositionTarget.Rendering += Render;
                    } else if (!moving && !probe && !timer.IsEnabled) {
                        CompositionTarget.Rendering -= Render;
                        timer.Start();
                    }
                    live = moving;
                    deadline = Math.Max(deadline + .25, clock.Elapsed.TotalSeconds + .04);
                    string cue = null;
                    if (!probe && !Console.IsInputRedirected && Console.KeyAvailable) {
                        var key = Console.ReadKey(true).Key;
                        if (clock.Elapsed.TotalSeconds >= nextCue)
                            cue = key == ConsoleKey.J ? "jump" : key == ConsoleKey.L ? "look" : null;
                    }
                    if (cue != null) {
                        Apply(await Request<Snapshot>(http, path + "/action", new { action = cue }), false);
                        nextCue = clock.Elapsed.TotalSeconds + 2;
                    }
                    await Task.Delay(Math.Max(1, (int)Math.Ceiling((deadline - clock.Elapsed.TotalSeconds) * 1000)));
                    if (stop) break;
                    Apply(await Request<Snapshot>(http, path), probe);
                    if (probe) break;
                }
            } finally {
                CompositionTarget.Rendering -= Render;
                timer.Stop();
                foreach (var cat in cats.Values) cat.Close();
            }
            await Request<object>(http, path + "/leave", new {});
        }
    }

    [STAThread]
    static int Main(string[] args) {
        Console.CancelKeyPress += delegate(object s, ConsoleCancelEventArgs e) { stop = e.Cancel = true; };
        var dispatcher = Dispatcher.CurrentDispatcher;
        dispatcher.BeginInvoke(new Action(async delegate {
            try { await Run(args); }
            catch (Exception ex) { Console.Error.WriteLine(ex.Message); Environment.ExitCode = 1; }
            finally { dispatcher.InvokeShutdown(); }
        }));
        Dispatcher.Run();
        return Environment.ExitCode;
    }
}
