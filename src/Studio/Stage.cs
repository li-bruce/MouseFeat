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
        readonly QuietZoneGuide zoneGuide=new QuietZoneGuide();
        bool showZone;
        public bool ShowQuietZone {
            get { return showZone; }
            set {
                if(showZone==value)return;
                showZone=value;
                if(!showZone)zoneGuide.Hide();
                redraw=true;
            }
        }
        internal double QuietGuideRadius {get{return zoneGuide.Radius;}}
        // Match motion::quiet_radii at 96 DPI, including the half-gap cap.
        // Live previews use the actual native anchor and radii below.
        public static double EffectiveQuietRadius(Options opt,int scene)
        {
            double size=opt.Size/100.0;
            int distance=scene==0?opt.Distance:opt.SceneDistance;
            if(distance<0)distance=scene==1?15:6;
            int requested=scene==0?opt.QuietRadius:opt.SceneQuietRadius;
            return Math.Min(requested-4+4*size,(20*size+15+distance)*.5);
        }
        void GuideExample(Options opt)
        {
            // Use the live camera scale, not the enlarged portrait scale:
            // even the largest radius must fit at the smallest pet size.
            double r=EffectiveQuietRadius(opt,demo);
            double zoom=(demo==0?1.625:1.175)/Math.Sqrt(opt.Size/100.0);
            double outer=(r+Math.Min(8,Math.Max(3,.30*r)))*zoom;
            var still=Paused && nativeView!=null ? nativeView.LastGuide : new NativePreview.Guide();
            if(still.Inner>0)
                zoneGuide.Place(still.X*.5,still.Y*.5,r*zoom,outer);
            else
                zoneGuide.Place(Math.Min(374,478-outer),151,r*zoom,outer);
        }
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
        readonly NativePreview.Edge[] edges=new NativePreview.Edge[32];
        int edgeCount;
        bool interactive=true, gestureSession;
        public bool Interactive {
            get { return interactive; }
            set {
                if(interactive==value)return;
                interactive=value;
                ClearInput(); redraw=true;
            }
        }
        System.Windows.Point? pressPoint;
        int pressTime;
        bool live, redraw=true, lastOutline, lastCat3D;
        public bool Cat3DAllowed { get; set; }
        double rigPhase;
        public double RigPhase { get { return rigPhase; } set { if(value!=rigPhase) {rigPhase=value;redraw=true;} } }
        int lastSize;
        public bool Frozen { get; private set; }
        int frameNumber;
        // In the catalog a PNG sequence is a film strip, even for a slot that
        // would normally launch a simulation such as chase or portal.
        internal bool InspectStrip;
        bool DirectFrames {get{return InspectStrip && art!=null && art.Player!=null && action>=0 && action<Clips.AllStates.Length;}}
        public string Counter
        {
            get { return art==null || art.Player==null ? "" : action>=8 && !DirectFrames?"场景预览":(frameNumber+1)+" / "+art.Player.Frames(action); }
        }
        Artwork art;
        Pet pet;
        public string Info(string key) { return art.Describe(key); }

        public Stage(Image image)
        {
            host=image;
            ((System.Windows.Controls.Grid)host.Parent).Children.Add(zoneGuide);
            host.MouseMove+=(s,e)=>{if(Interactive && !Paused && !Frozen)live=true;};
            host.MouseLeave+=(s,e)=>{animateUntil=clock.Elapsed.TotalSeconds+.21;ClearInput();motion=new Motion();guard=new CursorGuard();};
            host.MouseDown+=(s,e)=>{
                if(!Interactive || Paused || Frozen)return;
                live=true; clicked++;
                if(e.ChangedButton==MouseButton.Left)Queue(e,1);
                else if(e.ChangedButton==MouseButton.Right)Queue(e,4);
                else if(e.ChangedButton==MouseButton.Middle)Queue(e,16);
                if(e.ChangedButton==MouseButton.Left) {pressPoint=e.GetPosition(host);pressTime=e.Timestamp;}
            };
            host.MouseLeftButtonUp+=(s,e)=>{
                if(!Interactive || Paused || Frozen || !live)return;
                Queue(e,2);
                if(pressPoint.HasValue && unchecked((uint)(e.Timestamp-pressTime))<500 &&
                   (e.GetPosition(host)-pressPoint.Value).Length<=6) releases++;
                pressPoint=null;
            };
            host.MouseWheel+=(s,e)=>{if(Interactive && !Paused && !Frozen){live=true; wheel=Math.Sign(e.Delta);}};
        }
        void ClearInput()
        {
            gestureSession=live=false;
            clicked=wheel=releases=edgeCount=0;
            pressPoint=null;
            if(nativeView!=null)nativeView.BindEvents(null);
        }
        void Queue(MouseButtonEventArgs e,uint flags)
        {
            if(edgeCount==edges.Length)edgeCount=0;
            var pos=e.GetPosition(host);
            edges[edgeCount++]=new NativePreview.Edge{Flags=flags,Time=unchecked((uint)e.Timestamp),
                X=(int)Math.Round(pos.X),Y=(int)Math.Round(pos.Y)};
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
            redraw=true; ClearInput();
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
            else {pausedAt=now;ClearInput();}
            Paused=!Paused;
        }
        public void Play(int index)
        {
            if(art!=null) {
                if(index>=8 && nativeView==null && !(InspectStrip && art.Player!=null && index<Clips.AllStates.Length)) nativeView=new NativePreview(pet,0);
            }
            Paused=false;
            begin=last=clock.Elapsed.TotalSeconds;
            action=index; ClearInput(); Frozen=false;frameNumber=0; redraw=true;
        }
        public void Seek(int step)
        {
            if(action>=8 && !DirectFrames)Play(0);
            if(Paused)TogglePause();
            redraw=true;
            ClearInput();
            if(step==0 && Frozen)
            {
                begin=clock.Elapsed.TotalSeconds-(double)frameNumber/art.Player.Rate(action)/sampleSpeed;
                Frozen=false;return;
            }
            int count=art.Player.Frames(action);
            frameNumber=(frameNumber+step+count)%count; Frozen=true;
        }
        // Keep a global visibility override out of the saved scene. The
        // native ABI uses 0 to inherit, 1..3 for props and 4 for hidden.
        bool hideProps;
        internal void SetPointerVisibility(bool hide)
        {
            hideProps=hide;
            ClearInput();
            redraw=true;
        }
        internal int PointerCode(string pointer)
        {
            if(hideProps || pointer=="none")return 4;
            return pointer=="laser"?1:pointer=="bait"?2:pointer=="wand"?3:0;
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
            if(showZone && (Paused || Frozen || DirectFrames || nativeView==null || nativeView.LastGuide.Inner==0))
                GuideExample(opt);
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
            // An audition of a rest/random clip owns its clock until the
            // first actual gesture. Hover alone must not interrupt playback.
            bool gestures=live && !Frozen && RigPhase==0 && ClipSeconds<=0 &&
                action!=17 && (demo!=0 || opt.ChasePlay);
            gestureSession=gestures && (gestureSession || edgeCount>0 || wheel!=0);
            bool audition=(action>=11 && action<=20) || (action>=22 && action<=25);
            bool recognize=gestures && (!audition || gestureSession);
            // Frame packs use the desktop movement engine for live tracking,
            // while retaining the managed player for frame-by-frame editing.
            bool track=live && !DirectFrames && !Frozen && !audition;
            if((recognize || track) && nativeView==null)nativeView=new NativePreview(pet,0);
            if(!recognize)edgeCount=0;
            if(nativeView!=null && !DirectFrames && (art==null || action>=8 || recognize || track)){
                nativeView.Rig(cat3D?opt.CatRig:"");
                var cursor=live?Mouse.GetPosition(host):new System.Windows.Point();
                var state=new NativePreview.Frame {
                    Time=time,Delta=elapsed,RigPhase=ClipSeconds>0?3+(time/ClipSeconds)%1:RigPhase,
                    Action=audition && recognize?0:action,Live=live?1:0,
                    X=(int)Math.Round(cursor.X*target.PixelWidth/Math.Max(1,host.ActualWidth)),
                    Y=(int)Math.Round(cursor.Y*target.PixelHeight/Math.Max(1,host.ActualHeight)),
                    Size=opt.Size,Sleep=opt.Sleep,
                    Distance=demo==0?opt.Distance:opt.SceneDistance,Response=demo==0?opt.Response:opt.SceneResponse,
                    Prop=PointerCode(opt.ScenePointer),
                    Outline=opt.Outline?1:0,Gestures=opt.Gestures?1:0,
                    Clicks=clicked,Wheel=wheel,Cat3D=cat3D?1:0,
                    BoostPercent=opt.BoostPercent,PortalClicks=opt.PortalClicks,Releases=releases,
                    FreeMode=opt.FreeMode, FreeDelay=opt.FreeDelay, FreeInterval=opt.FreeInterval,
                    LookWeight=opt.LookWeight, StretchWeight=opt.StretchWeight, GroomWeight=opt.GroomWeight, PlayWeight=opt.PlayWeight,
                    ArchWeight=opt.ArchWeight, BallWeight=opt.BallWeight, LickWeight=opt.LickWeight,
                    ArrivalPounceWeight=opt.ArrivalPounceWeight, ArrivalSpinWeight=opt.ArrivalSpinWeight,
                    ArrivalProbeWeight=opt.ArrivalProbeWeight,
                    Down=live && (Mouse.LeftButton==MouseButtonState.Pressed || Mouse.RightButton==MouseButtonState.Pressed)?1:0
                };
                nativeView.BindEvents(recognize?(opt.Bindings??""):null,state.Prop);
                if(recognize)nativeView.Input(edges,edgeCount,unchecked((uint)Environment.TickCount),
                    (int)Math.Round(cursor.X),(int)Math.Round(cursor.Y),wheel);
                clicked=wheel=releases=edgeCount=0;
                host.Opacity=nativeView.Draw(target,state,opt.EffectiveQuietRadius,opt.FocusWeight);
                if(showZone){
                    var guide=nativeView.LastGuide;
                    if(guide.Inner>0)
                        zoneGuide.Place(guide.X*.5,guide.Y*.5,guide.Inner*.5,guide.Outer*.5);
                    else GuideExample(opt);
                }
                double work=Math.Min(.100,clock.Elapsed.TotalSeconds-now);
                drawBudget+=(work*1.14-drawBudget)*(work>drawBudget?.24:.12);
                return;
            }
            if(nativeView!=null){nativeView.BindEvents(null);nativeView.InvalidateSurface();}
            if(showZone)GuideExample(opt);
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
            p.Override=Clips.AllStates[action];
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
            zoneGuide.Hide();
            target=null;
            pet=null;
            ClipSeconds=0;
            Paused=live=false;
        }
        public void Dispose() { Clear(); }
    }
}
