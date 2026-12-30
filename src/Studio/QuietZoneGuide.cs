using System;
using System.Windows;
using System.Windows.Media;

namespace MouseFeat
{
    // The guide lives in the same zoomed grid as the preview image. It never
    // captures mouse events or writes into an exported frame or thumbnail.
    internal sealed class QuietZoneGuide : FrameworkElement
    {
        static readonly Brush Tint = Fill(28, 225, 93, 43);
        static readonly Pen Core = Stroke(238, 184, 60, 28, 1.35);
        static readonly Pen Edge = Stroke(202, 175, 64, 33, 1, true);
        static readonly Pen Halo = Stroke(190, 255, 255, 255, 3);
        static readonly Brush Center = Fill(255, 184, 60, 28);
        Point origin;
        double outer;
        internal double Radius {get; private set;}

        static Brush Fill(byte a, byte r, byte g, byte b)
        {
            var brush=new SolidColorBrush(Color.FromArgb(a,r,g,b));
            brush.Freeze();
            return brush;
        }
        static Pen Stroke(byte a, byte r, byte g, byte b, double width, bool dashed=false)
        {
            var pen=new Pen(Fill(a,r,g,b),width);
            if(dashed)pen.DashStyle=new DashStyle(new double[]{3,3},0);
            pen.Freeze();
            return pen;
        }
        internal QuietZoneGuide()
        {
            IsHitTestVisible=false;
            ClipToBounds=true;
            Visibility=Visibility.Collapsed;
        }
        internal void Hide()
        {
            Radius=0;
            Visibility=Visibility.Collapsed;
        }
        internal void Place(double x,double y,double innerRadius,double outerRadius)
        {
            if(Radius==innerRadius && outer==outerRadius && origin.X==x && origin.Y==y)return;
            origin=new Point(x,y);
            Radius=innerRadius;
            outer=outerRadius;
            Visibility=Visibility.Visible;
            InvalidateVisual();
        }
        protected override void OnRender(DrawingContext dc)
        {
            if(Radius<=0)return;
            dc.DrawEllipse(Tint,Halo,origin,Radius,Radius);
            dc.DrawEllipse(null,Core,origin,Radius,Radius);
            dc.DrawEllipse(null,Edge,origin,outer,outer);
            dc.DrawEllipse(Center,Halo,origin,2.7,2.7);
        }
    }
}
