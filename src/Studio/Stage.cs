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
    // The editor has its own enlarged GDI+ preview. The resident runs independently.
    internal sealed class Stage : IDisposable
    {
        readonly Image host;
        readonly Stopwatch clock=Stopwatch.StartNew();
        readonly Bitmap frame=new Bitmap(964,586,PixelFormat.Format32bppPArgb);
        readonly Graphics g;
        readonly WriteableBitmap target=new WriteableBitmap(964,586,192,192,PixelFormats.Pbgra32,null);
        Motion motion=new Motion();
        CursorGuard guard=new CursorGuard();
        double last, begin;
        int clicked, wheel, action;
        bool live, redraw=true, lastOutline;
        int lastSize;
        public bool Frozen { get; private set; }
        int frameNumber;
        public string Counter
        {
            get { return art.Player==null ? "" : (frameNumber+1)+" / "+art.Player.Frames(action); }
        }
        Artwork art;
        Pet pet;
        public string Info(string key) { return art.Describe(key); }

        public Stage(Image image)
        {
            host=image; host.Source=target; g=Graphics.FromImage(frame);
            host.MouseMove+=(s,e)=>live=true;
            host.MouseLeave+=(s,e)=>{live=false; motion=new Motion();guard=new CursorGuard();};
            host.MouseDown+=(s,e)=>{live=true; clicked++;};
            host.MouseWheel+=(s,e)=>{live=true; wheel=Math.Sign(e.Delta);};
        }
        public void Change(Pet value)
        {
            var fresh=new Artwork(value);
            if(art!=null) art.Dispose();
            pet=value; art=fresh;
            redraw=true;
        }
        public void Play(int index)
        {
            begin=clock.Elapsed.TotalSeconds;
            action=index; live=false; Frozen=false;frameNumber=0;
        }
        public void Seek(int step)
        {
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
        public void Render(Options opt,bool force=false)
        {
            double now=clock.Elapsed.TotalSeconds, elapsed=now-last;
            if(!force && !redraw && opt.Size==lastSize && opt.Outline==lastOutline &&
                (Frozen || elapsed<(live || art.Player!=null || (action!=0 && action!=7) ? .015 : .031))) return;
            redraw=false; lastSize=opt.Size; lastOutline=opt.Outline;
            last=now;
            double time=now-begin;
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
                bool native=string.IsNullOrEmpty(pet.Animation) && string.IsNullOrEmpty(pet.Image);
                p.X=482+(native?(action==7?11:14)*scale:0);
                p.Y=295+(native?(action==7?2:7)*scale:0);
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
        public static BitmapSource Portrait(Pet value)
        {
            using(var b=new Bitmap(186,126,PixelFormat.Format32bppPArgb))
            using(var gr=Graphics.FromImage(b))
            using(var painter=new Artwork(value))
            {
                bool native=string.IsNullOrEmpty(value.Animation) && string.IsNullOrEmpty(value.Image);
                var pose=Pose.Portrait(0,native ? 1.86f:2.06f);
                painter.Draw(gr,pose,native?121:93,native?80:63,true);
                var pixels=b.LockBits(new Rectangle(0,0,b.Width,b.Height),ImageLockMode.ReadOnly,b.PixelFormat);
                try
                {
                    var result=BitmapSource.Create(b.Width,b.Height,192,192,PixelFormats.Pbgra32,null,pixels.Scan0,pixels.Stride*b.Height,pixels.Stride);
                    result.Freeze(); return result;
                }
                finally { b.UnlockBits(pixels); }
            }
        }
        public void Dispose() { if(art!=null) art.Dispose(); g.Dispose(); frame.Dispose(); }
    }
}
