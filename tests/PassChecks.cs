using System;
using System.Drawing;
using System.Drawing.Imaging;

namespace MouseFeat
{
    internal static class PassChecks
    {
        public static void Run()
        {
            using(var b=new Bitmap(400,400,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(b))
            using(var art=new Artwork(Packs.BuiltIns()[1]))
            {
                foreach(int hz in new[]{30,60,120,144,240})
                foreach(int direction in new[]{-1,1})
                {
                    var motion=new Motion();
                    var guard=new CursorGuard();
                    var opt=new Options();
                    var f=new PointerFrame{Bounds=new Rectangle(-2000,-2000,4000,4000),Delta=1.0/hz,DpiScale=1.25f};
                    double maxLift=0, top=0, compression=0;
                    int min=255, largest=0, last=255, launches=0;
                    for(int i=-hz;i<hz;i++)
                    {
                        f.X=(int)Math.Round(direction*1100.0*(i<0 ? i*f.Delta : -Math.Min(.27,i*f.Delta)));
                        var p=motion.Advance(f.X,0,f.Bounds,f.Delta,1.25f,opt,0,0,false,false);
                        g.Clear(Color.Transparent);
                        art.Draw(g,p,(float)(200+p.X-f.X),(float)(200+p.Y),true);
                        int a=guard.Protect(g,new PointF(f.X-200,-200),f,p);
                        if(i>=1 && p.PassAge<=f.Delta+.00001) launches++;
                        if(i>=0)
                        {
                            Checks.Require(b.GetPixel(200,200).A==0,"blocked pointer");
                            min=Math.Min(min,a);
                            largest=Math.Max(largest,Math.Abs(a-last));
                            maxLift=Math.Max(maxLift,p.Lift);
                            if(p.PassAge>.14) compression=Math.Max(compression,p.Squash);
                            top=Math.Max(top,-p.Y);
                        }
                        last=a;
                    }
                    Checks.Require(launches==1 && maxLift>.94 && top>45 && compression>.66,"pass arc "+hz);
                    Checks.Require(min>=150 && min<228 && largest<=36 && last==255,"opacity discontinuity "+hz);
                    if(direction==1)Console.WriteLine("PASS {0}Hz leap min alpha={1}, max change={2}, lateral excursion={3:F1}px",hz,min,largest,top);
                }
                foreach(bool disabled in new[]{false,true})
                {
                    var motion=new Motion();var opt=new Options{Gestures=!disabled};
                    for(int i=0;i<480;i++)
                    {
                        int x=(disabled ? (i%16)*12 : i%2);
                        var p=motion.Advance(x,0,new RectangleF(-1000,-1000,2000,2000),1.0/144,1,opt,0,0,false,false);
                        Checks.Require(p.Lift==0,"jitter or disabled gestures caused a pass");
                    }
                }
            }
        }
    }
}
