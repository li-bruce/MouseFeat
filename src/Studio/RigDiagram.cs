using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Media3D;

namespace MouseFeat
{
    // The native volume renderer returns its own unprojected control points.
    // One sample covers the spine, face, four articulated legs and 18 tail
    // links. No second live pet or animation timer is created for this view.
    internal sealed class RigDiagram : Grid
    {
        [DefaultDllImportSearchPaths(DllImportSearchPath.AssemblyDirectory|DllImportSearchPath.System32)]
        [DllImport("mousefeat_preview.dll",CallingConvention=CallingConvention.Cdecl)]
        static extern int mf_preview_skeleton_v1(int action,double phase,[In] float[] values,int count,
            [Out] float[] points,int capacity);
        internal static readonly double[] Neutral=new double[5];
        internal static readonly Brush Selected=new SolidColorBrush(Color.FromRgb(222,80,32));
        internal static readonly int[] Channels={0,1,2,3,4,2,3};
        static readonly int[] Anchors={6,4,13,19,41,16,22};
        internal readonly Point[] Points=new Point[Anchors.Length];
        readonly OrthographicCamera camera=new OrthographicCamera();
        readonly Model3DGroup world=new Model3DGroup();
        readonly RigMesh actor=new RigMesh(false),ghost=new RigMesh(true);
        readonly float[] input=new float[8],output=new float[42*3];
        readonly Point3D[] current=new Point3D[43],previous=new Point3D[43];
        int action=-1;
        double phase,yaw=6,elevation=23;
        Vector3D right,up;
        Point3D center;
        double factor;
        bool overlay,locked;

        internal RigDiagram()
        {
            ClipToBounds=true;
            world.Children.Add(new AmbientLight(Color.FromRgb(146,153,148)));
            world.Children.Add(new DirectionalLight(Color.FromRgb(163,166,156),new Vector3D(-.23,-.85,-.6)));
            world.Children.Add(new DirectionalLight(Color.FromRgb(85,99,100),new Vector3D(.7,-.2,.8)));
            world.Children.Add(actor.Model);
            var view=new Viewport3D{Camera=camera,IsHitTestVisible=false};
            view.Children.Add(new ModelVisual3D{Content=world});
            Children.Add(view);
        }
        void Sample(double t,double[] angles)
        {
            for(int i=0;i<5;i++)input[3+i]=(float)angles[i];
            if(mf_preview_skeleton_v1(action,t,input,input.Length,output,output.Length)!=1)
                throw new InvalidDataException("请检查 3D 骨架动作与角度。");
        }
        Point3D Node(int i)
        {
            // The cat's +Y points down. WPF's camera uses +Y as up.
            return new Point3D(output[3*i],-output[3*i+1],output[3*i+2]);
        }
        void Read(double t,double[] angles,Point3D[] points,RigMesh mesh)
        {
            Sample(t,angles);
            for(int i=0;i<42;i++)points[i]=Node(i);
            // The crown is just a visual guide between the native ear tips.
            var earMid=points[7]+(points[8]-points[7])*.5;
            points[42]=points[5]+(earMid-points[5])*.54;
            mesh.Place(points);
        }
        internal void Pose(int id,int frame,int count,double[] scale,double[] angles,double[] last)
        {
            double time=(double)frame/count;
            bool changed=action!=id || time!=phase;
            for(int i=0;i<3;i++){
                changed|=input[i]!=(float)scale[i];
                input[i]=(float)scale[i];
            }
            action=id;phase=time;
            if(last!=null)Read((double)((frame+count-1)%count)/count,last,previous,ghost);
            if(overlay!=(last!=null)){
                overlay=!overlay;
                if(overlay)world.Children.Add(ghost.Model);
                else world.Children.Remove(ghost.Model);
            }
            Read(time,angles,current,actor);
            if(changed || !locked)Fit();
            else ProjectAll();
        }
        internal void Orbit(double horizontal,double vertical)
        {
            yaw=(yaw+horizontal)%360;
            elevation=Math.Max(-76,Math.Min(82,elevation+vertical));
            Fit();
        }
        internal void ResetView(){yaw=6;elevation=23;Fit();}
        internal void Lock(bool value){locked=value;}
        internal bool HasGhost {get{return overlay;}}
        internal Point3D Landmark(int node){return current[node];}

        // The same orthographic basis drives the WPF camera and the draggable
        // Thumb overlays. Reframe only at rest so dragging cannot chase a
        // moving scale or origin.
        void Fit()
        {
            double a=yaw*Math.PI/180,b=elevation*Math.PI/180;
            var direction=new Vector3D(Math.Sin(a)*Math.Cos(b),Math.Sin(b),Math.Cos(a)*Math.Cos(b));
            right=new Vector3D(Math.Cos(a),0,-Math.Sin(a));
            up=Vector3D.CrossProduct(direction,right);
            double left=Double.PositiveInfinity,top=left,rightEdge=-left,bottom=-left;
            for(int i=0;i<current.Length;i++){
                var v=(Vector3D)current[i];
                double x=Vector3D.DotProduct(v,right),y=Vector3D.DotProduct(v,up);
                left=Math.Min(left,x);rightEdge=Math.Max(rightEdge,x);
                top=Math.Min(top,y);bottom=Math.Max(bottom,y);
            }
            center=(Point3D)(right*((left+rightEdge)/2)+up*((top+bottom)/2));
            factor=Math.Min(4.9,Math.Min((Width-42)/(rightEdge-left),(Height-36)/(bottom-top)));
            camera.Position=center+direction*230;
            camera.UpDirection=up;
            camera.LookDirection=-direction;
            camera.Width=Width/factor;
            camera.NearPlaneDistance=1;
            camera.FarPlaneDistance=490;
            InvalidateVisual();
            ProjectAll();
        }
        static readonly Pen Ground=new Pen(new SolidColorBrush(Color.FromRgb(228,226,220)),.7);
        protected override void OnRender(DrawingContext dc)
        {
            base.OnRender(dc);
            // Project the reference floor once per camera change. Keep thin
            // grid lines antialiased even on WPF's software renderer.
            if(Math.Abs(elevation)<4)return;
            for(int i=-13;i<=11;i++){
                double k=i*10;
                dc.DrawLine(Ground,Project(new Point3D(k,-22,-130)),Project(new Point3D(k,-22,110)));
                dc.DrawLine(Ground,Project(new Point3D(-130,-22,k)),Project(new Point3D(110,-22,k)));
            }
        }
        Point Project(Point3D p)
        {
            Vector3D v=p-center;
            return new Point(Width/2+factor*Vector3D.DotProduct(v,right),
                Height/2-factor*Vector3D.DotProduct(v,up));
        }
        void ProjectAll()
        {
            for(int j=0;j<Anchors.Length;j++)Points[j]=Project(current[Anchors[j]]);
        }

        // Project the real 3D motion curve of the selected handle. Nearest
        // point tracking follows the underlying axis even after an orbit.
        const int Steps=24;
        readonly Point[] path=new Point[Steps+1];
        Point origin,cursorStart;
        double limit,startValue;
        bool edgeOn;
        internal void BeginDrag(int handle,Point cursor,double[] angles,int range)
        {
            int channel=Channels[handle];
            limit=range;startValue=angles[channel];origin=Points[handle];cursorStart=cursor;
            var sample=(double[])angles.Clone();
            double span=0;
            for(int i=0;i<=Steps;i++){
                sample[channel]=range*(2.0*i/Steps-1);
                Sample(phase,sample);
                path[i]=Project(Node(Anchors[handle]));
                if(i>0)span+=(path[i]-path[i-1]).Length;
            }
            edgeOn=span<16;
            locked=true;
        }
        internal double DragValue(Point cursor)
        {
            Vector change=cursor-cursorStart;
            if(edgeOn)return startValue-change.Y*.7;
            var target=origin+change;
            double distance=Double.PositiveInfinity,value=startValue;
            for(int i=0;i<Steps;i++){
                Vector line=path[i+1]-path[i];
                double t=Vector.Multiply(target-path[i],line)/Math.Max(1e-8,line.LengthSquared);
                t=Math.Max(0,Math.Min(1,t));
                double angle=limit*(2*(i+t)/Steps-1);
                double delta=(angle-startValue)*.024;
                double cost=(target-(path[i]+line*t)).LengthSquared+delta*delta;
                if(cost<distance){distance=cost;value=angle;}
            }
            return value;
        }
    }
}
