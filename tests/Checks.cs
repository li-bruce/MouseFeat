using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Threading;

namespace MouseFeat
{
    internal static class Checks
    {
        internal static void Require(bool ok,string msg) { if(!ok) throw new Exception(msg); }
        [STAThread] public static int Main(string[] args)
        {
            try
            {
                PackChecks.Run();
                CasePreferencesChecks.Run();
                ScenePersistenceChecks.Run();
                ChasePackChecks();
                AssetChecks.Run();
                Console.WriteLine("PASS packs, PNG, ZIP and preferences");
                SleepChecks.Run(args.Contains("--soak"));
                MotionChecks();
                TimelineChecks.Run();
                PassChecks.Run();
                RigChecks.Run();
                RigCanvasChecks.Run();
                CoatChecks.Run();
                BindingChecks.Run();
                MotionExchangeChecks.Run();
                GlbExportChecks.Run();
                MotionInstructionChecks.Run();
                DesignChecks.Run(args.Contains("--demo"));
                StudioChecks.Run(args.Contains("--demo"));
                Bench();
                if(args.Contains("--demo")) Contact();
                if(args.Contains("--desktop")) {
                    OverlayChecks.Run(); DesktopBench();
                    if(args.Contains("--soak")) SleepChecks.Desktop();
                    Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",Path.GetFullPath("build/smoke"));
                    using(var signal=new EventWaitHandle(false,EventResetMode.AutoReset))
                        Program.Run(new System.Windows.Application { ShutdownMode=System.Windows.ShutdownMode.OnExplicitShutdown },
                            signal,new string[0],true);
                    Console.WriteLine("PASS actual application window, close to tray, reopen, shutdown");
                }
                return 0;
            }
            catch(Exception ex) { Console.Error.WriteLine(ex); return 1; }
        }
        static void ChasePackChecks()
        {
            var dir=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"MouseFeat-clips-"+Guid.NewGuid().ToString("N"))).FullName;
            try
            {
                const string json="{\"version\":1,\"name\":\"追逐\",\"cell\":32,\"actions\":{\"boost\":{\"fps\":24},\"portal\":{\"fps\":20}}}";
                string manifest=Path.Combine(dir,"pet.json");
                File.WriteAllText(manifest,json);
                string idle=Path.Combine(dir,"idle.png");
                using(var cell=new Bitmap(32,32)) {
                    cell.SetPixel(16,16,Color.Orange);
                    cell.Save(idle,ImageFormat.Png);
                }
                File.Copy(idle,Path.Combine(dir,"chase.png"));
                using(var clips=new Clips(Convert.FromBase64String(Import.Load(dir).Animation))) {
                    Require(clips.Actions.SequenceEqual(new[]{"idle","chase"}) && clips.Describe("boost")=="沿用 chase",
                        "optional chase with no other sheets");
                }
                foreach(string key in Clips.States.Skip(1)) File.Copy(idle,Path.Combine(dir,key+".png"));
                File.Copy(idle,Path.Combine(dir,"portal.png"));
                string boost=Directory.CreateDirectory(Path.Combine(dir,"boost")).FullName;
                File.Copy(idle,Path.Combine(boost,"01.png"));
                File.Copy(idle,Path.Combine(boost,"02.png"));
                using(var legacy=new Clips(Convert.FromBase64String(Import.Load(dir).Animation))) {
                    Require(legacy.Actions.Length==11 && legacy.Describe("groom")=="沿用 idle","legacy eleven-sheet pack");
                }
                foreach(string key in Clips.FreeStates) File.Copy(idle,Path.Combine(dir,key+".png"));
                var pet=Import.Load(dir);
                pet.Name="追逐二号";
                byte[] renamed=Import.RenamedZip(pet);
                // A normal ZIP tool may also include the parent folder entry.
                using(var stream=new MemoryStream()) {
                    using(var src=new ZipArchive(new MemoryStream(renamed),ZipArchiveMode.Read))
                    using(var zip=new ZipArchive(stream,ZipArchiveMode.Create,true)) {
                        zip.CreateEntry("pet/");
                        foreach(var item in src.Entries)
                            using(var input=item.Open())
                            using(var output=zip.CreateEntry("pet/"+item.Name).Open()) input.CopyTo(output);
                    }
                    using(var clips=new Clips(stream.ToArray())) {
                        Require(clips.Name==pet.Name && clips.Actions.Length==15 && clips.Actions.SequenceEqual(Clips.AllStates),
                            "full chase pack rename and re-import");
                        Require(clips.Rate(9)==24 && clips.Frames(9)==2 && clips.Rate(10)==20,"extra clip timing");
                    }
                }
                foreach(string bad in new[]{json.Replace("24","61"),json.Replace("boost","unknown")}) {
                    File.WriteAllText(manifest,bad);
                    bool rejected=false;
                    try { Import.Load(dir); } catch(InvalidDataException) { rejected=true; }
                    Require(rejected,"invalid extra action or rate");
                }
            }
            finally { Directory.Delete(dir,true); }
            Console.WriteLine("PASS optional chase and free clips, 11/15-sheet round trip and validation");
        }
        static double Pct(List<double> values,double quantile)
        {
            return values.OrderBy(n=>n).ElementAt((int)((values.Count-1)*quantile));
        }
        static void MotionChecks()
        {
            foreach(int hz in new[]{30,60,120,144,240})
            {
                var motion=new Motion(); var options=new Options();
                var bounds=new RectangleF(-1920,-80,1920,1080);
                Pose p=new Pose();
                for(int i=0;i<hz*3;i++)
                {
                    p=motion.Advance(-1840+500.0*i/hz,400,bounds,1.0/hz,1,options,0,0,false,false);
                    Require(!double.IsNaN(p.X) && bounds.Contains((float)p.X,(float)p.Y),"motion escaped");
                }
                Require(p.Run>.95 && p.X < -380 && p.X > -420,"walk "+p.X);
                for(int i=0;i<hz*14;i++) p=motion.Advance(-345,400,bounds,1.0/hz,1,options,0,0,false,false);
                Require(p.Nap>.99 && p.Run<.01,"settle");
                for(int i=0;i<hz/5;i++) p=motion.Advance(-345,400,bounds,1.0/hz,1,options,i==0?1:0,0,false,false);
                Require(p.Nap<.1 && p.Hit>.2,"wake and swat");
                for(int i=0;i<hz/4;i++) p=motion.Advance(-345+i*4,410,bounds,1.0/hz,1,options,0,i==0?1:0,true,false);
                Require(p.Grip>.8 && p.Tuck>.94,"drag and roll");
                for(int i=0;i<hz;i++) p=motion.Advance(-1,-80,bounds,1.0/hz,1,options,0,0,false,false);
                Require(p.X<=-26 && p.Y>=-54 && p.Roll==0,"corner");
            }
            using(var b=new Bitmap(400,400,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(b))
            {
                var guard=new CursorGuard();
                var p=Pose.Portrait(0,1); p.X=260; p.Y=200;
                var f=new PointerFrame{X=170,Y=200,DpiScale=1,Delta=1.0/60};
                guard.Protect(g,PointF.Empty,f,p);
                f.X=200;
                g.Clear(Color.Black);
                byte alpha=guard.Protect(g,PointF.Empty,f,p);
                Require(alpha>=220 && alpha<255,"reversal must ease instead of blinking out");
                for(int x=190;x<345;x++) for(int y=190;y<210;y++)
                    Require(b.GetPixel(x,y).A==0,"protected corridor");
                g.Clear(Color.Red);
                f.Left=true;
                guard.Protect(g,PointF.Empty,f,p);
                Require(b.GetPixel(218,200).A==0 && b.GetPixel(230,200).A==255,"drag mask");
            }
            Console.WriteLine("PASS 30/60/120/144/240 Hz simulation, corner and pointer masks");
        }
        static void Bench()
        {
            using(var bmp=new Bitmap(496,496,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(bmp))
            using(var art=new Artwork(Packs.BuiltIns()[0]))
            {
                var watch=Stopwatch.StartNew(); var samples=new List<double>();
                var motion=new Motion(); var guard=new CursorGuard(); var options=new Options();
                var f=new PointerFrame{Bounds=new Rectangle(0,0,1920,1080),DpiScale=1.25f,Delta=1.0/120};
                for(int i=0;i<1400;i++)
                {
                    f.X=960+(int)(430*Math.Cos(i*.026)); f.Y=540+(int)(210*Math.Sin(i*.037));
                    long t=watch.ElapsedTicks;
                    var p=motion.Advance(f.X,f.Y,f.Bounds,f.Delta,1.25f,options,i%80==1?1:0,i%320==10?1:0,false,false);
                    g.Clear(Color.Transparent);
                    art.Draw(g,p,(float)p.X-f.X+248,(float)p.Y-f.Y+248,true);
                    guard.Protect(g,new PointF(f.X-248,f.Y-248),f,p);
                    g.Flush(System.Drawing.Drawing2D.FlushIntention.Sync);
                    if(i>=200) samples.Add((watch.ElapsedTicks-t)*1000.0/Stopwatch.Frequency);
                }
                Console.WriteLine("Black cat incl. mask (1200 draws, 496px) ms  median {0:F3}  P95 {1:F3}  max {2:F3}",
                    Pct(samples,.5),Pct(samples,.95),samples.Max());
            }
        }
        static void DesktopBench()
        {
            using(var art=new Artwork(Packs.BuiltIns()[0]))
            {
                var guard=new CursorGuard(); var motion=new Motion(); var opt=new Options();
                var times=new List<double>();
                using(var overlay=new Overlay((g,o,f)=>{
                    if(f.Seconds>.22 && f.Seconds<1.98) times.Add(f.Delta*1000);
                    var p=motion.Advance(f.X+25*Math.Cos(13*f.Seconds),f.Y+25*Math.Sin(13*f.Seconds),f.Bounds,f.Delta,
                        f.DpiScale,opt,0,0,false,false);
                    art.Draw(g,p,(float)(p.X-o.X),(float)(p.Y-o.Y),true);
                    guard.Protect(g,o,f,p);
                },dpi=>2*(int)Math.Ceiling(198*dpi),()=>0))
                {
                    overlay.Start(); Thread.Sleep(2100);
                    if(overlay.Error!=null) throw overlay.Error;
                    Require(overlay.FrameCount>35,"desktop frames");
                }
                Console.WriteLine("PASS layered window incl. cat (zero final alpha) n={0} interval ms median {1:F3} P95 {2:F3} max {3:F3}",times.Count,Pct(times,.5),Pct(times,.95),times.Max());
            }
        }
        static void Contact()
        {
            var pets=Packs.BuiltIns();
            MakeIcon(pets[0]);
            using(var b=new Bitmap(1120,680))
            using(var g=Graphics.FromImage(b))
            {
                g.Clear(ColorTranslator.FromHtml("#D9EFE7"));
                for(int r=0;r<3;r++)
                using(var art=new Artwork(pets[r]))
                    for(int i=0;i<4;i++)
                    {
                        var p=Pose.Portrait(.08,2.65f);
                        if(i==1) {p.Run=1; p.Step=1.5; p.Face=p.Spine=p.Tail=0;}
                        if(i==2) {p.Hit=1; p.Face=.8;}
                        if(i==3) {p.Nap=1; p.Blink=1;}
                        art.Draw(g,p,177+i*280,142+r*224,true);
                    }
                b.Save("build/contact.png",ImageFormat.Png);
            }
        }
        static void MakeIcon(Pet pet)
        {
            int[] sizes={16,24,32,48,64,128,256};
            using(var art=new Artwork(pet))
            using(var writer=new BinaryWriter(File.Create("src/app.ico")))
            {
                writer.Write((short)0);writer.Write((short)1);writer.Write((short)sizes.Length);
                var data=new List<byte[]>();int offset=6+sizes.Length*16;
                foreach(int side in sizes)
                using(var bmp=new Bitmap(side,side))
                using(var gr=Graphics.FromImage(bmp))
                using(var stream=new MemoryStream())
                {
                    art.IconFace(gr,side);
                    bmp.Save(stream,ImageFormat.Png);
                    writer.Write((byte)side);writer.Write((byte)side);writer.Write((short)0);
                    writer.Write((short)1);writer.Write((short)32);writer.Write((int)stream.Length);writer.Write(offset);
                    data.Add(stream.ToArray());offset+=(int)stream.Length;
                }
                foreach(byte[] img in data)writer.Write(img);
            }
        }
    }
}
