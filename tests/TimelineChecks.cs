using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;

namespace MouseFeat
{
    internal static class TimelineChecks
    {
        public static void Run()
        {
            var bird=Import.Bird();
            using(var art=new Artwork(bird))
            using(var image=new Bitmap(400,400,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(image))
            {
                var pose=Pose.Portrait(0,1);
                foreach(int hz in new[]{60,120,144})
                {
                    foreach(string cue in new[]{"click","roll","dizzy"})
                    {
                        pose.Event++; pose.Cue=cue;
                        bool done=false;
                        int last=-1;
                        int frames=art.Player.Frames(Array.IndexOf(Clips.States,cue));
                        for(int n=0;n<2*hz;n++)
                        {
                            pose.Time+=1.0/hz;
                            art.Draw(g,pose,200,200,true);
                            pose.Cue=null;
                            if(art.Player.Playing!=cue) done=true;
                            else
                            {
                                int frame=art.Player.FrameIndex;
                                Checks.Require(!done && frame>=last && frame<=last+1,"out of order "+cue);
                                last=frame;
                            }
                        }
                        Checks.Require(done && last==frames-1,"incomplete "+cue);
                    }
                }
                pose.Speed=235; art.Draw(g,pose,200,200,true);
                Checks.Require(art.Player.Playing=="run","run");
                pose.Speed=180; art.Draw(g,pose,200,200,true);
                Checks.Require(art.Player.Playing=="run","avoid switching near threshold");
                pose.Speed=155; pose.Run=1; art.Draw(g,pose,200,200,true);
                Checks.Require(art.Player.Playing=="walk","walk");
                pose.Time+=.375;
                pose.Speed=250;art.Draw(g,pose,200,200,true);
                Checks.Require(art.Player.FrameIndex==4,"walk to run must keep half-cycle");
                pose.Speed=140;art.Draw(g,pose,200,200,true);
                Checks.Require(art.Player.FrameIndex==6,"run to walk must keep half-cycle");
                pose.Grip=.8; art.Draw(g,pose,200,200,true);
                Checks.Require(art.Player.Playing=="drag","drag");
                pose.Grip=0;pose.Nap=1;art.Draw(g,pose,200,200,true);
                Checks.Require(art.Player.Playing=="sleep","sleep");
                for(int i=0;i<16;i++)
                {
                    double a=i*Math.PI/8;
                    var guard=new CursorGuard();
                    var f=new PointerFrame{X=200-(int)(28*Math.Cos(a)),Y=200-(int)(28*Math.Sin(a)),DpiScale=1,Delta=.0167};
                    guard.Protect(g,PointF.Empty,f,pose);
                    f.X=f.Y=200;
                    g.Clear(Color.Red);guard.Protect(g,PointF.Empty,f,pose);
                    for(int k=0;k<=140;k++)
                        Checks.Require(image.GetPixel((int)(200+k*Math.Cos(a)),(int)(200+k*Math.Sin(a))).A==0,"path mask direction "+i);
                }
            }
            var motion=new Motion();var opt=new Options();double max=0;
            for(int i=0;i<80;i++)
            {
                var p=motion.Advance(720+90*Math.Cos(i*Math.PI/8),450,new RectangleF(0,0,1920,1080),1.0/60,1,opt,0,0,false,false);
                max=Math.Max(p.Dizzy,max);
            }
            Checks.Require(max>.8,"shake");
            Console.WriteLine("PASS authored frame order at 60/120/144 Hz, all triggers, 16 protected directions");
        }
    }
}
