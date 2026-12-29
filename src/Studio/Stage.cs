using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Windows;
using System.Windows.Media.Imaging;
using System.Windows.Input;
using Image=System.Windows.Controls.Image;
using PixelFormats=System.Windows.Media.PixelFormats;
using Rectangle=System.Drawing.Rectangle;

namespace MouseFeat
{
    // Vector pets and chase scenes share native code with the resident.
    // The editable PNG timeline keeps its own frame cursor for single stepping.
    internal sealed class Stage : IDisposable
    {
        readonly Image host;
        readonly Stopwatch clock=Stopwatch.StartNew();
        Bitmap frame;
        Graphics g;
        NativePreview nativeView;
        int demo;
        WriteableBitmap target;
        Motion motion=new Motion();
        CursorGuard guard=new CursorGuard();
        double last, begin, animateUntil, drawBudget, scheduled;
        int clicked, wheel, action, releases;
        System.Windows.Point? pressPoint;
        int pressTime;
        bool live, redraw=true, lastOutline, lastCat3D;
        public bool Cat3DAllowed { get; set; }
        double rigPhase;
        public double RigPhase { get { return rigPhase; } set { if(value!=rigPhase) {rigPhase=value;redraw=true;} } }
        int lastSize;
        public bool Frozen { get; private set; }
        int frameNumber;
        public string Counter
        {
            get { return art==null || art.Player==null ? "" : action>=8?"场景预览":(frameNumber+1)+" / "+art.Player.Frames(action); }
        }
        Artwork art;
        Pet pet;
        public string Info(string key) { return art.Describe(key); }

        public Stage(Image image)
        {
            host=image;
            host.MouseMove+=(s,e)=>live=true;
            host.MouseLeave+=(s,e)=>{animateUntil=clock.Elapsed.TotalSeconds+.21;live=false; pressPoint=null; releases=0; motion=new Motion();guard=new CursorGuard();};
            host.MouseDown+=(s,e)=>{
                live=true; clicked++;
                if(e.ChangedButton==MouseButton.Left) {pressPoint=e.GetPosition(host);pressTime=e.Timestamp;}
            };
            host.MouseLeftButtonUp+=(s,e)=>{
                if(pressPoint.HasValue && unchecked((uint)(e.Timestamp-pressTime))<500 &&
                   (e.GetPosition(host)-pressPoint.Value).Length<=6) releases++;
                pressPoint=null;
            };
            host.MouseWheel+=(s,e)=>{live=true; wheel=Math.Sign(e.Delta);};
        }
        static bool Vector(Pet value) { return String.IsNullOrEmpty(value.Image) && String.IsNullOrEmpty(value.Animation); }
        public void Change(Pet value,int mode=0)
        {
            // Opening the library alone needs no full-resolution playback surface.
            if(target==null)host.Source=target=new WriteableBitmap(964,586,192,192,PixelFormats.Pbgra32,null);
            var nextNative=mode!=0 || Vector(value) ? new NativePreview(value,mode) : null;
            var fresh=nextNative==null ? new Artwork(value) : null;
            Release();
            nativeView=nextNative;
            if(fresh!=null){
                frame=new Bitmap(target.PixelWidth,target.PixelHeight,PixelFormat.Format32bppPArgb);
                g=Graphics.FromImage(frame);
            }
            demo=mode; pet=value; art=fresh; ClipSeconds=0; drawBudget=0;
            redraw=true; live=false; clicked=wheel=releases=0; pressPoint=null;
            motion=new Motion(); guard=new CursorGuard();
        }
        public double ClipSeconds {get;set;}
        internal MeshAsset Catalog {get{return nativeView.Catalog;}}
        internal void BindMesh(string mapping){nativeView.BindMesh(mapping);redraw=true;}
        public int Playing {get{return action;}}
        // Transport freezes the preview's clock, not the desktop or the UI thread.
        double sampleSpeed=1;
        double pausedAt;
        public bool Paused { get; private set; }
        public double PlaybackRate {
            get {return sampleSpeed;}
            set {
                double now=Paused?pausedAt:clock.Elapsed.TotalSeconds;
                begin=now-(now-begin)*sampleSpeed/value;
                sampleSpeed=value;
            }
        }
        public void TogglePause()
        {
            double now=clock.Elapsed.TotalSeconds;
            if(Paused){begin+=now-pausedAt;last=now;}
            else pausedAt=now;
            Paused=!Paused;
        }
        public void Play(int index)
        {
            if(art!=null) {
                if(index>=8 && nativeView==null) nativeView=new NativePreview(pet,0);
            }
            Paused=false;
            begin=last=clock.Elapsed.TotalSeconds;
            action=index; live=false; releases=0;pressPoint=null; Frozen=false;frameNumber=0; redraw=true;
        }
        public void Seek(int step)
        {
            if(action>=8)Play(0);
            redraw=true;
            live=false;
            if(step==0 && Frozen)
            {
                begin=clock.Elapsed.TotalSeconds-(double)frameNumber/art.Player.Rate(action);
                Frozen=false;return;
            }
            int count=art.Player.Frames(action);
            frameNumber=(frameNumber+step+count)%count; Frozen=true;
        }
        // Retain fractional time between presentation ticks. Resetting to
        // "now" on every draw would halve throughput just over a tick budget.
        internal static bool Due(double now,double step,ref double scheduled)
        {
            if(now<scheduled+step) return false;
            scheduled=Math.Max(scheduled+step,now-step);
            return true;
        }
        public void Render(Options opt,bool force=false)
        {
            if(Paused)return;
            double now=Paused?pausedAt:clock.Elapsed.TotalSeconds, elapsed=now-last;
            bool moving=live || now<animateUntil || demo!=0 || (art!=null && art.Player!=null) || (action!=0 && action!=7);
            bool cat3D=Cat3DAllowed && opt.Cat3D;
            // WPF supplies presentation ticks. Give an expensive rig room
            // for the UI thread without capping light scenes on fast screens.
            double minStep=moving?drawBudget:Math.Max(.030,drawBudget);
            if(force || redraw || opt.Size!=lastSize || opt.Outline!=lastOutline || cat3D!=lastCat3D)
                scheduled=now;
            else if(Frozen || RigPhase>0 || !Due(now,minStep,ref scheduled)) return;
            redraw=false; lastSize=opt.Size; lastOutline=opt.Outline; lastCat3D=cat3D;
            last=now;
            double time=(now-begin)*sampleSpeed;
            elapsed*=sampleSpeed;
            // A frame pack can switch repeatedly between the managed single-frame
            // inspector and a native scene. Keep one native decoder per selection.
            if(nativeView!=null && (art==null || action>=8)){
                nativeView.Rig(cat3D?opt.CatRig:"");
                var cursor=live?Mouse.GetPosition(host):new System.Windows.Point();
                var state=new NativePreview.Frame {
                    Time=time,Delta=elapsed,RigPhase=ClipSeconds>0?3+(time/ClipSeconds)%1:RigPhase,Action=action,Live=live?1:0,
                    X=(int)Math.Round(cursor.X*target.PixelWidth/Math.Max(1,host.ActualWidth)),
                    Y=(int)Math.Round(cursor.Y*target.PixelHeight/Math.Max(1,host.ActualHeight)),
                    Size=opt.Size,Sleep=opt.Sleep,
                    Distance=demo==0?opt.Distance:opt.SceneDistance,Response=demo==0?opt.Response:opt.SceneResponse,
                    Prop=opt.ScenePointer=="wand"?3:opt.ScenePointer=="bait"?2:opt.ScenePointer=="laser"?1:opt.ScenePointer=="none"?4:0,
                    Outline=opt.Outline?1:0,Gestures=opt.Gestures?1:0,
                    Clicks=clicked,Wheel=wheel,Cat3D=cat3D?1:0,
                    BoostPercent=opt.BoostPercent,PortalClicks=opt.PortalClicks,Releases=releases,
                    FreeMode=opt.FreeMode, FreeDelay=opt.FreeDelay, FreeInterval=opt.FreeInterval,
                    LookWeight=opt.LookWeight, StretchWeight=opt.StretchWeight, GroomWeight=opt.GroomWeight, PlayWeight=opt.PlayWeight,
                    ArchWeight=opt.ArchWeight, BallWeight=opt.BallWeight, LickWeight=opt.LickWeight,
                    Down=live && (Mouse.LeftButton==MouseButtonState.Pressed || Mouse.RightButton==MouseButtonState.Pressed)?1:0
                };
                clicked=wheel=releases=0;
                host.Opacity=nativeView.Draw(target,state);
                double work=Math.Min(.100,clock.Elapsed.TotalSeconds-now);
                drawBudget+=(work*1.14-drawBudget)*(work>drawBudget?.24:.12);
                return;
            }
            if(nativeView!=null)nativeView.InvalidateSurface();
            float scale=5.4f*(float)Math.Sqrt(opt.Size/100f);
            if(!String.IsNullOrEmpty(pet.Animation)) scale*=1.1f;
            g.Clear(Color.Transparent);
            Pose p;
            var pointer=new PointerFrame();
            if(live && !Frozen)
            {
                var m=Mouse.GetPosition(host);
                pointer.X=(int)(m.X*2); pointer.Y=(int)(m.Y*2);
                pointer.Delta=elapsed; pointer.DpiScale=scale*100/opt.Size;
                pointer.Left=Mouse.LeftButton==MouseButtonState.Pressed;
                pointer.Right=Mouse.RightButton==MouseButtonState.Pressed;
                p=motion.Advance(m.X*2,m.Y*2,new RectangleF(0,0,964,586),elapsed,scale,opt,clicked,wheel,
                    Mouse.LeftButton==MouseButtonState.Pressed || Mouse.RightButton==MouseButtonState.Pressed,false);
                clicked=wheel=0;
            }
            else
            {
                p=Display(Frozen?(double)frameNumber/art.Player.Rate(action):time,scale,action);
                p.X=482; p.Y=295;
            }
            art.Draw(g,p,(float)p.X,(float)p.Y,opt.Outline);
            host.Opacity=live && !Frozen ? guard.Protect(g,PointF.Empty,pointer,p)/255.0 : 1;
            if(art.Player!=null && !live) frameNumber=art.Player.FrameIndex;
            var rect=new Rectangle(0,0,frame.Width,frame.Height);
            var bits=frame.LockBits(rect,ImageLockMode.ReadOnly,frame.PixelFormat);
            try {target.WritePixels(new Int32Rect(0,0,rect.Width,rect.Height),bits.Scan0,bits.Stride*rect.Height,bits.Stride);}
            finally {frame.UnlockBits(bits);}
        }
        public static Pose Display(double time,float scale,int action)
        {
            var p=Pose.Portrait(time,scale);
            p.Override=Clips.States[action];
            p.Blink=Math.Max(0,1-Math.Abs(time%4.2-2.8)/.1);
            switch(action)
            {
                case 1: case 2:
                    p.Step=time*(action==1?12:25); p.Run=action==1?.77:1;
                    p.Face=.18; p.Spine=.04; p.Tail=.09; break;
                case 3:
                    p.Hit=Math.Pow(Math.Max(0,Math.Sin((time+.04)*5.4)),1.3); p.Face=.8; break;
                case 4: p.Grip=.95; p.Face=.35; p.Step=time*13; p.Run=.6; break;
                case 5:
                    double a=Math.Min(1,(time%1.5)/.78);
                    p.Tuck=Math.Sin(a*Math.PI);
                    p.Roll=2*Math.PI*a*a*(3-2*a); break;
                case 6: p.Dizzy=.95; break;
                case 7: p.Nap=1; p.Blink=1; break;
            }
            return p;
        }
        public static BitmapSource Portrait(Pet value,int mode=0,int prop=0,bool cat3D=false,string rig="",int density=1)
        {
            if(mode!=0 || Vector(value)){
                using(var view=new NativePreview(value,mode)){
                    if(value.IsMesh)cat3D=false;
                    if(cat3D)view.Rig(rig);
                    var still=new WriteableBitmap(186*density,126*density,192,192,PixelFormats.Pbgra32,null);
                    view.Draw(still,new NativePreview.Frame{Action=-1,Size=100,Outline=1,Prop=prop,
                        Time=.25,Delta=.016,Cat3D=cat3D?1:0});
                    still.Freeze();
                    return still;
                }
            }
            using(var b=new Bitmap(186*density,126*density,PixelFormat.Format32bppPArgb))
            using(var gr=Graphics.FromImage(b))
            using(var painter=new Artwork(value))
            {
                var pose=Pose.Portrait(0,2.06f*density);
                painter.Draw(gr,pose,93*density,63*density,true);
                var pixels=b.LockBits(new Rectangle(0,0,b.Width,b.Height),ImageLockMode.ReadOnly,b.PixelFormat);
                try
                {
                    var result=BitmapSource.Create(b.Width,b.Height,192,192,PixelFormats.Pbgra32,null,pixels.Scan0,pixels.Stride*b.Height,pixels.Stride);
                    result.Freeze(); return result;
                }
                finally { b.UnlockBits(pixels); }
            }
        }
        void Release()
        {
            if(nativeView!=null){nativeView.Dispose();nativeView=null;}
            if(art!=null){art.Dispose();art=null;}
            if(g!=null){g.Dispose();g=null;}
            if(frame!=null){frame.Dispose();frame=null;}
        }
        public void Clear()
        {
            Release();
            host.Source=null;
            target=null;
            pet=null;
            ClipSeconds=0;
            Paused=live=false;
        }
        public void Dispose() { Clear(); }
    }
}
