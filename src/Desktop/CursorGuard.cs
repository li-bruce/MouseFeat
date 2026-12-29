using System;
using System.Drawing;
using System.Drawing.Drawing2D;

namespace MouseFeat
{
    // Runs after every renderer (including arbitrary PNGs). Never moves or replaces the OS pointer.
    internal sealed class CursorGuard
    {
        bool have;
        double x,y,opacity=1;
        public byte Protect(Graphics g,PointF origin,PointerFrame f,Pose p)
        {
            double dx = have ? f.X-x : 0, dy = have ? f.Y-y : 0;
            x=f.X; y=f.Y; have=true;
            double distance=Math.Sqrt(dx*dx+dy*dy), dt=Math.Max(.001,Math.Min(.1,f.Delta));
            double ahead=Math.Min(140*f.DpiScale, distance*.085/dt);
            double ux=distance==0 ? 0 : dx/distance, uy=distance==0 ? 0 : dy/distance;
            double hx=p.X-x, hy=p.Y-y;
            double t=Math.Max(0,Math.Min(ahead,hx*ux+hy*uy));
            double nearest=Math.Sqrt(Math.Pow(hx-t*ux,2)+Math.Pow(hy-t*uy,2));
            double clear=(nearest-16*p.Scale-9*f.DpiScale)/(11*p.Scale);
            // Avoid switching the entire surface off when a single velocity sample points at it.
            // Animate opacity along the leap. Hit testing and the actual pointer disk stay independent.
            double proximity=1-Math.Max(0,Math.Min(1,clear));
            double desired=1-Math.Max(.39*p.Lift,.32*proximity);
            bool dragging=f.Left || f.Right || p.Grip>.2;
            if(dragging) desired=.30;
            double change=(desired-opacity)*(1-Math.Exp(-dt*(desired<opacity?34:23)));
            double limit=Math.Min(.14,dt*6.8);
            opacity+=Math.Max(-limit,Math.Min(limit,change));
            // At lift-off a full-length cutout would slice the departing body. Expand the
            // projection back to its normal length once the pet has cleared the pointer.
            if(!dragging && p.PassAge<.065)
            {
                double clearPath=Math.Max(0,Math.Min(1,(p.PassAge-.025)/.040));
                ahead*=clearPath*clearPath*(3-2*clearPath);
            }
            var saved=g.Save();
            g.CompositingMode=CompositingMode.SourceCopy;
            g.SmoothingMode=SmoothingMode.None;
            float r=(f.Left || f.Right ? 22 : 15)*f.DpiScale;
            float cx=f.X-origin.X, cy=f.Y-origin.Y;
            g.FillEllipse(Brushes.Transparent,cx-r,cy-r,2*r,2*r);
            if(ahead>.5)
            {
                g.TranslateTransform(cx,cy);
                g.RotateTransform((float)(Math.Atan2(uy,ux)*180/Math.PI));
                g.FillRectangle(Brushes.Transparent,0,-r,(float)ahead,r*2);
                g.FillEllipse(Brushes.Transparent,(float)ahead-r,-r,r*2,r*2);
            }
            g.Restore(saved);
            return (byte)Math.Round(255*opacity);
        }
    }
}
