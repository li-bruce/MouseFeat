using System;
using System.Collections.Generic;
using System.Windows.Media;
using System.Windows.Media.Media3D;

namespace MouseFeat
{
    // All link and joint meshes are shared, frozen unit solids. Only their
    // transforms change with a frame. Orbiting touches just the camera.
    internal sealed class RigMesh
    {
        static Material Paint(byte r,byte g,byte b)
        {
            var color=new SolidColorBrush(Color.FromRgb(r,g,b));
            var paint=new MaterialGroup();
            paint.Children.Add(new DiffuseMaterial(color));
            paint.Children.Add(new SpecularMaterial(new SolidColorBrush(Color.FromRgb(59,59,64)),18));
            paint.Freeze();
            return paint;
        }
        // A cool neutral rig separates the active orange handle from the
        // projected links. The previous pose remains light in every view.
        static readonly Material Spine=Paint(53,66,88), Joint=Paint(109,127,160), Pale=Paint(154,165,181),
            Dark=Paint(28,34,46), Foot=Paint(81,96,128), Ear=Paint(93,107,141), Trace=Paint(181,185,193);
        static readonly MeshGeometry3D Sphere=Solid(14,true,false);
        static readonly MeshGeometry3D Rod=Solid(8,false,false);
        static readonly MeshGeometry3D Bone=Solid(6,false,true);

        static MeshGeometry3D Solid(int sides,bool sphere,bool taper)
        {
            var geometry=new MeshGeometry3D();
            int rings=sphere?10:taper?2:1;
            for(int i=0;i<=rings;i++){
                double t=(double)i/rings;
                double r=sphere?Math.Sin(Math.PI*t):taper?(i==1?1:.23):1;
                double h=sphere?-Math.Cos(Math.PI*t):taper && i==1?.28:t;
                for(int j=0;j<sides;j++){
                    double a=2*Math.PI*j/sides;
                    double x=r*Math.Cos(a),y=r*Math.Sin(a);
                    geometry.Positions.Add(new Point3D(x,y,h));
                    if(sphere)geometry.Normals.Add(new Vector3D(x,y,h));
                    if(i==0)continue;
                    int u=(i-1)*sides+j,v=(i-1)*sides+(j+1)%sides;
                    var faces=geometry.TriangleIndices;
                    faces.Add(u);faces.Add(v);faces.Add(u+sides);
                    faces.Add(v);faces.Add(v+sides);faces.Add(u+sides);
                }
            }
            geometry.Freeze();
            return geometry;
        }

        sealed class Link
        {
            internal int Start,End;
            internal double Radius;
            internal MatrixTransform3D Transform=new MatrixTransform3D();
        }

        readonly List<Link> parts=new List<Link>();
        readonly bool ghost;
        internal readonly Model3DGroup Model=new Model3DGroup();

        internal RigMesh(bool ghost)
        {
            this.ghost=ghost;
            // Hip, lumbar spine, crest, ribcage, shoulders and skull.
            for(int i=0;i<5;i++)Bar(i,i+1,i==4?1.65:1.12,Spine,i==4);
            for(int i=0;i<=5;i++)Dot(i,i==0 || i>=4?1.78:1.14,Joint);
            // An open skull cage keeps the nose pitch and ear tilt visible.
            Bar(5,6,1.25,Spine,true);
            for(int side=0;side<2;side++){
                int ear=7+side,eye=9+side;
                Bar(42,ear,.77,Ear);
                Bar(ear,eye,.69,Ear);
                Bar(eye,6,.68,Spine);
                Bar(5,eye,.52,Ear);
                Bar(eye,42,.47,Ear);
                Dot(ear,.93,Joint);
                Dot(eye,1.34,Dark);
            }
            Bar(5,42,.82,Spine);
            Dot(6,1.2,Joint);

            // Both sides of each limb share one rotation channel, but their
            // contact targets and knee bends are independent in the renderer.
            for(int leg=0;leg<4;leg++){
                int root=11+3*leg;
                var color=leg%2==0?Foot:Spine;
                Bar(leg<2?4:0,root,.76,Pale);
                Bar(root,root+1,1.72,color,true);
                Bar(root+1,root+2,1.39,color,true);
                Dot(root,1.28,color);Dot(root+1,1.20,Joint);Dot(root+2,1.32,color);
            }
            Bar(0,23,.92,Spine);
            for(int i=23;i<=41;i++){
                double size=1.24-(i-23)*.035;
                if(i<41)Bar(i,i+1,size,Spine);
                Dot(i,(i-23)%3==0?size+.35:size,(i-23)%3==0?Joint:Spine);
            }
            if(!ghost){
                // A translucent guide makes the torso and skull readable
                // without obscuring the true joint centers underneath.
                var skin=new DiffuseMaterial(new SolidColorBrush(Color.FromArgb(31,105,125,163)));
                skin.Freeze();
                Dot(0,10.7,skin);
                Dot(2,9.8,skin);
                Dot(4,10.4,skin);
                Dot(5,14.6,skin);
            }
        }

        void Dot(int index,double radius,Material material){Bar(index,index,radius,material);}
        void Bar(int a,int b,double r,Material material,bool tapered=false)
        {
            var link=new Link{Start=a,End=b,Radius=ghost?(a==b?.57:.26):r};
            var mesh=a==b?Sphere:tapered && !ghost?Bone:Rod;
            var part=new GeometryModel3D(mesh,ghost?Trace:material){Transform=link.Transform};
            Model.Children.Add(part);parts.Add(link);
        }
        static Matrix3D Connect(Point3D a,Point3D b,double radius)
        {
            var w=b-a;
            if(w.LengthSquared<1e-10)
                return new Matrix3D(radius,0,0,0, 0,radius,0,0, 0,0,radius,0, a.X,a.Y,a.Z,1);
            var axis=w;
            axis.Normalize();
            var normal=Math.Abs(axis.Y)>.9?new Vector3D(1,0,0):new Vector3D(0,1,0);
            var u=Vector3D.CrossProduct(normal,axis);
            u.Normalize();u*=radius;
            var v=Vector3D.CrossProduct(axis,u);
            return new Matrix3D(u.X,u.Y,u.Z,0, v.X,v.Y,v.Z,0, w.X,w.Y,w.Z,0, a.X,a.Y,a.Z,1);
        }
        internal void Place(Point3D[] p)
        {
            foreach(var part in parts)
                part.Transform.Matrix=Connect(p[part.Start],p[part.End],part.Radius);
        }

    }
}
