using System;
using System.Drawing;

namespace MouseFeat
{
    internal sealed class Companion : IDisposable
    {
        readonly Overlay overlay;
        readonly Motion motion = new Motion();
        readonly CursorGuard guard = new CursorGuard();
        Artwork art;
        sealed class Selection { public Pet Pet; public Options Options; }
        volatile Selection selected;
        Selection drawing;
        byte alpha;
        int floor;
        public Companion(Pet pet,Options options)
        {
            Select(pet,options);
            overlay=new Overlay(Draw,Side,()=>alpha,()=>floor);
        }
        public void Select(Pet pet,Options options) { selected=new Selection{Pet=pet.Copy(),Options=options.Copy()}; }
        public void Start() { overlay.Start(); }
        public void SetVisible(bool on) { overlay.SetVisible(on); }
        public Exception Error { get {return overlay.Error;} }
        public int Frames { get {return overlay.FrameCount;} }
        int Side(float dpi)
        {
            var o=selected.Options;
            return 2*(int)Math.Ceiling(dpi*(o.Size*1.84+o.Distance+2));
        }
        void Draw(Graphics g,PointF origin,PointerFrame f)
        {
            var active=selected;
            if(active!=drawing)
            {
                if(art!=null) art.Dispose();
                art=new Artwork(active.Pet);
                drawing=active;
            }
            var o=active.Options;
            var p=motion.Advance(f.X,f.Y,f.Bounds,f.Delta,f.DpiScale*o.Size/100,o,
                f.Clicks,f.Wheel,f.Left||f.Right,false);
            art.Draw(g,p,(float)(p.X-origin.X),(float)(p.Y-origin.Y),o.Outline);
            floor=art.Player==null ? (p.Nap>.01 && p.Nap<.98 ? 60 : 0) : art.Player.CurrentRate;
            alpha=guard.Protect(g,origin,f,p);
        }
        public void Dispose()
        {
            overlay.Dispose();
            if(art!=null) art.Dispose();
        }
    }
}
