using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Collections.Generic;

namespace MouseFeat
{
    // A renderer belongs to one drawing thread. Resources live as long as the selected skin.
    internal sealed class Artwork : IDisposable
    {
        readonly Pet pet;
        readonly Bitmap sticker;
        readonly Clips animation;
        public Clips Player { get { return animation; } }
        public string[] Actions { get { return animation==null ? Clips.States : animation.Actions; } }
        public string Describe(string name) { return animation==null ? "" : animation.Describe(name); }
        readonly List<IDisposable> owned = new List<IDisposable>();
        readonly Brush fur, back, cheek, snout, ear, lining, boot, pad, iris, ink, milk, shine, rim, gold, stripe;
        readonly Pen key, crease, smile, whisker, glint, halo, thin, zed;
        readonly GraphicsPath head, pinna, inside, path;
        readonly Pen tailOuter, tailDark, tailLight, tailEnd, leg, legOuter;
        Graphics g;
        static float Sin(double a) { return (float)Math.Sin(a); }
        static float Cos(double a) { return (float)Math.Cos(a); }
        static float F(double a) { return (float)a; }

        T Keep<T>(T obj) where T : IDisposable { owned.Add(obj); return obj; }
        Brush Paint(Color color) { return Keep(new SolidBrush(color)); }
        Pen Stroke(Brush b, float width)
        {
            return Keep(new Pen(b, width) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round });
        }
        static Color Blend(Color a, Color b, double t)
        {
            return Color.FromArgb((int)(a.R+(b.R-a.R)*t),(int)(a.G+(b.G-a.G)*t),(int)(a.B+(b.B-a.B)*t));
        }
        static Color Hex(string h) { return ColorTranslator.FromHtml(h); }
        Brush Shade(Color start, Color end, float top, float bottom)
        {
            return Keep(new LinearGradientBrush(new PointF(0,top),new PointF(0,bottom),start,end));
        }
        public Artwork(Pet value)
        {
            pet = value;
            if (!String.IsNullOrEmpty(pet.Animation))
            {
                animation = Keep(new Clips(Convert.FromBase64String(pet.Animation)));
                return;
            }
            if (!String.IsNullOrEmpty(pet.Image)) sticker = Keep(Packs.Decode(pet));
            Color body = Hex(pet.Body), white = Hex("#FFFDF6"), dark = Hex("#141423");
            Color deep = Blend(body,dark,.38), tip = Hex(pet.Belly), light = Blend(body,white,.14);
            ink = Paint(dark); milk = Paint(white); fur = Paint(body); boot = Paint(tip);
            rim = Paint(Color.FromArgb(247,255,255,249));
            back = Shade(light,deep,-19,20);
            cheek = Shade(light,body,-16,8);
            snout = Paint(Blend(body,white,.085));
            ear = Paint(Blend(body,dark,.12));
            lining = Paint(Hex(pet.Inner));
            pad = Paint(Blend(Hex(pet.Inner),dark,.06));
            iris = Shade(Blend(Hex(pet.Iris),dark,.17),Blend(Hex(pet.Iris),white,.16),-7,7);
            shine = Paint(Color.FromArgb(133,white));
            gold = Paint(Hex("#FFBD46"));
            stripe = Paint(Hex("#58BDA4"));
            key = Stroke(Paint(Blend(deep,dark,.42)),.85f);
            crease = Stroke(Paint(Blend(body,dark,.58)),.82f);
            smile = Stroke(Paint(body.GetBrightness() < .43 ? Blend(white,body,.68) : dark),.83f);
            whisker = Stroke(Paint(Blend(body,body.GetBrightness() < .45 ? white : dark,.52)),.67f);
            glint = Stroke(shine,.89f);
            halo = Stroke(rim,3.75f); thin = Stroke(milk,1.29f);
            zed = Stroke(ink,1.35f);
            float weight = pet.Tail == "brush" ? 12 : 6.7f;
            tailOuter = Stroke(rim,weight + 3.1f);
            tailDark = Stroke(ear,weight);
            tailLight = Stroke(Paint(Blend(body,white,.085)),weight*.69f);
            tailEnd = Stroke(boot,weight*.8f);
            leg=Stroke(ear,8.1f); legOuter=Stroke(rim,11.3f);

            path = Keep(new GraphicsPath());
            head = Keep(new GraphicsPath());
            head.AddBezier(-18,1,-18,-9,-10,-14,0,-14);
            head.AddBezier(0,-14,10,-14,18,-9,18,1);
            head.AddBezier(18,1,19,10,8,13.9f,0,13.6f);
            head.AddBezier(0,13.6f,-8,13.9f,-19,10,-18,1);
            head.CloseFigure();
            pinna = Keep(new GraphicsPath()); inside = Keep(new GraphicsPath());
            MakeEar();
        }

        // Coordinates for the right ear. Draw the matching ear with a reflected local transform.
        void MakeEar()
        {
            switch (pet.Ears)
            {
                case "round":
                    pinna.AddEllipse(6,-19,13,13);
                    inside.AddEllipse(9,-16.5f,7.5f,8); break;
                case "long":
                    pinna.AddBezier(4,-9,1,-39,21,-46,13,-10);
                    inside.AddBezier(6,-10,6,-33,17,-40,11,-10); break;
                case "fold":
                    pinna.AddBezier(7,-12,17,-19,27,-6,21,4);
                    pinna.AddBezier(21,4,15,10,15,-3,7,-12);
                    inside.AddBezier(11,-10,18,-14,23,-1,20,1); break;
                default:
                    pinna.AddBezier(3,-11,6,-14,13,-20,15.5f,-19.5f);
                    pinna.AddBezier(15.5f,-19.5f,18,-19,18.4f,-9,16,-3);
                    inside.AddBezier(7,-11,9,-13,13,-16,14.4f,-16.1f);
                    inside.AddBezier(14.4f,-16.1f,15.4f,-15,16,-10,14.4f,-6); break;
            }
            pinna.CloseFigure(); inside.CloseFigure();
        }

        void Oval(Brush b, float x,float y,float rx,float ry)
        {
            g.FillEllipse(b,x-rx,y-ry,rx*2,ry*2);
        }
        void Line(Pen p,float x,float y,float u,float v) { g.DrawLine(p,x,y,u,v); }
        void Star(float x,float y,float r,Brush color)
        {
            path.Reset();
            for (int i=0;i<8;i++)
            {
                double a = i*Math.PI/4, b = (i+1)*Math.PI/4;
                float f = i%2 == 0 ? r : .4f*r;
                float h = i%2 == 0 ? .4f*r : r;
                path.AddLine(x+Cos(a)*f,y+Sin(a)*f,x+Cos(b)*h,y+Sin(b)*h);
            }
            g.FillPath(color,path);
        }
        public void Draw(Graphics graphics, Pose p, float x, float y, bool outline)
        {
            g = graphics;
            GraphicsState saved = g.Save();
            try { DrawPose(p,x,y,outline); }
            finally { graphics.Restore(saved); }
        }
        void DrawPose(Pose p,float x,float y,bool outline)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TranslateTransform(x,y);
            g.ScaleTransform(p.Scale,p.Scale);
            // Shared take-off, bank and landing, also for user-supplied artwork.
            if(p.Lift>0 || p.Squash>0)
            {
                g.RotateTransform(F(12*p.Lean));
                g.ScaleTransform(F(1+.10*p.Squash+.035*p.Lift), F(1-.13*p.Squash+.07*p.Lift));
            }
            if(animation!=null)
            {
                animation.Draw(g,p);
                return;
            }
            float run = F(p.Run*(1-p.Nap)*(1-p.Lift)), nap = F(p.Nap), tuck = F(p.Tuck);
            float bob = Sin(p.Time*3)*.5f - Math.Abs(Sin(p.Step))*2.15f*run;
            float squeeze = F(.07*p.Hit + .055*p.Tuck);
            g.TranslateTransform(0,bob + 3*nap);
            g.RotateTransform(F(p.Roll*180/Math.PI + 11*p.Dizzy*Sin(p.Time*17)));
            g.ScaleTransform(1+squeeze,1-squeeze);
            if (sticker != null)
            {
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                float s = 46f / Math.Max(sticker.Width,sticker.Height);
                g.RotateTransform(5*Sin(p.Time*2)+run*8*Sin(p.Step)+nap*17);
                g.ScaleTransform(1+nap*.14f,1-nap*.19f);
                g.DrawImage(sticker,-sticker.Width*s*.5f,-sticker.Height*s*.5f,sticker.Width*s,sticker.Height*s);
            }
            else
            {
                float dx = Cos(p.Spine), dy = Sin(p.Spine);
                float reach = (24*pet.Bulk + run*4)*(1-.6f*tuck-.23f*F(p.Lift));
                float hipX = -dx*reach*(1-nap) - 14*nap;
                float hipY = (-dy*reach*.78f - 5)*(1-nap) - 5*nap;
                float radius = (14.4f + nap*1.8f) * pet.Bulk;
                float angle = 9*Cos(p.Face) + 4*run*Sin(p.Step) - 18*nap;
                // The silhouette pass surrounds the whole rig without seams between joints.
                if (outline) Rig(p,true,hipX,hipY,radius,dx,dy,angle);
                Rig(p,false,hipX,hipY,radius,dx,dy,angle);
                if (nap > .05f) Curl(nap,outline);
            }
            if (p.Dizzy > .02)
            {
                for (int i=0;i<3;i++)
                {
                    double a = p.Time*5+i*2.094;
                    Star(Cos(a)*17,-24+Sin(a)*3,F(p.Dizzy)*3.4f,gold);
                }
            }
            if (nap > .65)
            {
                for (int i=0;i<2;i++)
                {
                    float a = (float)((p.Time*.48 + i*.5)%1);
                    float r = Sin(a*Math.PI)*3.5f*nap;
                    if (r < .55f) continue;
                    float zx = 16+a*10, zy = -13-a*19;
                    Line(halo,zx-r,zy-r,zx+r,zy-r); Line(halo,zx+r,zy-r,zx-r,zy+r); Line(halo,zx-r,zy+r,zx+r,zy+r);
                    Line(zed,zx-r,zy-r,zx+r,zy-r); Line(zed,zx+r,zy-r,zx-r,zy+r); Line(zed,zx-r,zy+r,zx+r,zy+r);
                }
            }
        }

        void Rig(Pose p,bool border,float x,float y,float r,float dx,float dy,float tilt)
        {
            float run = F(p.Run*(1-p.Nap)*(1-p.Lift)), tuck=F(Math.Max(p.Tuck,.84*p.Lift)), nap=F(p.Nap);
            DrawTail(p,border,x,y);
            for (int side=-1;side<=1;side+=2)
            {
                float shift = -Sin(p.Step)*run*side*8;
                float px = x + side*(-dy*10)*(1-.46f*tuck) + dx*shift;
                float py = y + side*(dx*9)*(1-.46f*tuck) + dy*shift + 5-3*tuck;
                Line(border?legOuter:leg,x*.78f,y*.78f,px,py);
                Foot(border,px,py,5.55f,side,false);
            }
            GraphicsState torso = g.Save();
            g.TranslateTransform(x*.66f,y*.66f);
            g.RotateTransform(F(Math.Atan2(y,x)*180/Math.PI));
            float w = r + F(Math.Sqrt(x*x+y*y))*.31f;
            float h = r + Sin(p.Time*3)*.53f + nap*1.7f;
            if (border) Oval(rim,0,0,w+1.6f,h+1.6f);
            else
            {
                Oval(back,0,0,w,h);
                g.DrawEllipse(key,-w,-h,w*2,h*2);
                if (pet.Mark == "spots")
                {
                    Oval(boot,w*.39f,-.31f*h,.36f*r,.42f*r);
                    Oval(boot,w*.63f,.32f*h,.18f*r,.15f*r);
                }
                g.DrawBezier(glint, w*.28f,h*.81f,w*.55f,h*.8f,w*.72f,h*.53f,w*.82f,h*.26f);
            }
            g.Restore(torso);
            for (int s=-1;s<=1;s+=2)
            {
                float swing = run * Sin(p.Step)*s*8.5f;
                float push = F((p.Paw == s ? p.Hit : 0)*1.0 + p.Grip);
                push = Math.Min(1,push);
                float u = s*10.4f*(1-run) + run*(-dy*s*11+dx*6);
                float v = 11.4f*(1-run) + run*(dx*s*10+dy*7+3);
                u = (u + dx*swing)*(1-push) + (Cos(p.Face)*22 - Sin(p.Face)*s*5.3f)*push;
                v = (v + dy*swing)*(1-push) + (Sin(p.Face)*22 + Cos(p.Face)*s*5.3f)*push;
                u *= 1-.25f*nap-.4f*tuck; v *= 1-.36f*tuck;
                Line(border?legOuter:leg,s*5,4,u,v);
                Foot(border,u,v,5.05f+push*1.65f,s,push>.44f);
                if (!border && push > .1f && p.Grip < .3f)
                    Star(u+Cos(p.Face)*9,v+Sin(p.Face)*9,push*3.5f,gold);
            }
            if (!border && pet.Ears == "point" && pet.Mark == "solid")
            {
                Oval(stripe,-1,9,11.4f,6.4f);
                Oval(gold,1.6f,14,2.75f,2.75f);
                Oval(ink,1.6f,14.7f,.64f,.74f);
                Oval(milk,.95f,12.95f,.68f,.51f);
            }
            var save = g.Save();
            g.TranslateTransform(0,nap*2-1.2f*run);
            g.RotateTransform(tilt);
            for(int side=-1;side<=1 && pet.Ears!="none";side+=2)
            {
                var flip = g.Save();
                g.ScaleTransform(side,1);
                float twitch = F(Math.Pow(Math.Max(0,Sin(3.4*p.Time+side)),24));
                g.TranslateTransform(11,-7); g.RotateTransform(4*twitch+13*nap+6*run*Sin(p.Step));
                g.TranslateTransform(-11,7);
                if (border) g.DrawPath(halo,pinna);
                else
                {
                    g.FillPath(ear,pinna); g.DrawPath(key,pinna);
                    g.FillPath(lining,inside);
                }
                g.Restore(flip);
            }
            if (border) g.DrawPath(halo,head);
            else Face(p);
            g.Restore(save);
        }

        void Foot(bool border,float x,float y,float radius,int side,bool lifted)
        {
            if (border) { Oval(rim,x,y,radius+1.5f,radius+1.5f); return; }
            bool light = pet.Mark == "socks" || pet.Mark == "blaze";
            Oval(light ? boot : fur,x,y,radius,radius);
            g.DrawEllipse(key,x-radius,y-radius,2*radius,2*radius);
            if (lifted)
            {
                Oval(pad,x,y+1,2.95f,2.35f);
                for(int i=-1;i<=1;i++) Oval(pad,x+i*2.68f,y-2.6f+Math.Abs(i)*.65f,1,1.08f);
            }
            else
            {
                Line(crease,x+side*1.6f,y+radius-1.8f,x+side*1.75f,y+radius-.68f);
                Line(crease,x-side*.72f,y+radius-1.42f,x-side*.88f,y+radius-.5f);
            }
        }
        void Face(Pose p)
        {
            g.FillPath(cheek,head); g.DrawPath(key,head);
            if (pet.Mark == "blaze")
            {
                path.Reset();
                path.AddBezier(-16,2,-7,6,-3,2,0,-3);
                path.AddBezier(0,-3,3,2,7,6,16,2);
                path.AddBezier(16,2,15,16,-15,16,-16,2);
                g.FillPath(boot,path);
            }
            if (pet.Mark == "spots")
            {
                Oval(boot,-8,-4,7,6); Oval(boot,3,-9,2.6f,2.2f);
            }
            g.DrawBezier(glint,-10,-9.2f,-9,-10.3f,-6.6f,-11.2f,-5.4f,-11.2f);
            float lookX = Cos(p.Face), lookY=Sin(p.Face);
            g.TranslateTransform(lookX*1.25f,lookY*.9f);
            for (int side=-1;side<=1;side+=2)
            {
                float u = side*7.25f;
                float v = .6f;
                if (p.Dizzy > .4f)
                {
                    Line(smile,u-2.9f,v-2.9f,u+2.9f,v+2.9f); Line(smile,u+2.9f,v-2.9f,u-2.9f,v+2.9f);
                }
                else if (p.Blink > .82)
                {
                    g.DrawBezier(smile,u-3.4f,v,u-2,v+2.5f,u+2,v+2.5f,u+3.4f,v);
                }
                else
                {
                    float open = F(1-p.Blink);
                    Oval(ink,u,v,5.35f,6.08f*open);
                    Oval(iris,u,v,4.72f,5.47f*open);
                    float k = u + .87f*lookX;
                    Oval(ink,k,v+lookY*.59f*open,2.82f,4.58f*open);
                    Oval(milk,k-1.01f,v-1.98f*open,1.29f,1.36f*open);
                    Oval(milk,k+1.12f,v+1.66f*open,.56f,.56f*open);
                }
                Oval(pet.Mark=="blaze"?boot:snout,1.45f*side,6.3f,2.42f,2.13f);
                Line(whisker,side*12.4f,5,side*20.3f,4.35f);
                Line(whisker,side*12,6.75f,side*19.1f,8.7f);
                g.DrawBezier(smile,0,6,0,7.8f,side*2.13f,8,side*2.62f,6.66f);
            }
            Oval(pad,0,5.37f,1.58f,1.08f);
        }
        void DrawTail(Pose p,bool border,float x,float y)
        {
            if (pet.Tail=="none") return;
            if (pet.Tail=="puff")
            {
                Oval(border?rim:boot,x-Cos(p.Tail)*12,y-Sin(p.Tail)*12-6,border?9:7.5f,border?9:7.5f);
                return;
            }
            float dx = -Cos(p.Tail), dy=-Sin(p.Tail);
            float swing = 11*Sin(p.Time*3.5)+4*Sin(p.Step)*F(p.Run)+F(9*p.Lean);
            float len = pet.TailLength*(1-F(p.Tuck)*.58f)*(1-F(p.Nap));
            // The tucked rear tail is entirely inside the haunch. GDI+ can report
            // OutOfMemory for a nearly collapsed cubic, especially the shorter brush tip.
            // The sleeping silhouette uses the separate foreground Curl.
            if (len < .10f) return;
            float bend = 21*Cos(p.Tail) - 10*Sin(p.Tail)+swing;
            float a = x + dx*21*len, b=y+dy*19*len;
            float c = x+(dx*36 - dy*bend)*len, d=y+(dy*31 + dx*bend)*len;
            float u = x+(dx*18 - dy*bend*1.24f)*len, v=y+(dy*18 + dx*bend*1.24f)*len;
            if (border) g.DrawBezier(tailOuter,x,y,a,b,c,d,u,v);
            else
            {
                g.DrawBezier(tailDark,x,y,a,b,c,d,u,v);
                g.DrawBezier(tailLight,x,y,a,b,c,d,u,v);
                if(pet.Tail=="brush" || pet.Mark=="socks")
                    g.DrawBezier(tailEnd, .064f*x+.288f*a+.432f*c+.216f*u,.064f*y+.288f*b+.432f*d+.216f*v,
                        .16f*a+.48f*c+.36f*u,.16f*b+.48f*d+.36f*v,.4f*c+.6f*u,.4f*d+.6f*v,u,v);
            }
        }
        void Curl(float nap,bool border)
        {
            if (pet.Tail=="none" || pet.Tail=="puff") return;
            var save=g.Save();
            g.TranslateTransform(-21*nap,0);
            g.ScaleTransform(nap,nap);
            g.TranslateTransform(21,0);
            float end = 5;
            if (border) g.DrawBezier(tailOuter,-26,0,-35,16,-12,21,end,15);
            g.DrawBezier(tailDark,-26,0,-35,16,-12,21,end,15);
            g.DrawBezier(tailLight,-26,0,-35,16,-12,21,end,15);
            g.Restore(save);
        }
        internal void IconFace(Graphics target,int size)
        {
            g=target;
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.TranslateTransform(size*.5f,size*.57f); g.ScaleTransform(size/43f,size/43f);
            foreach(int side in new[]{1,-1})
            {
                var save=g.Save(); g.ScaleTransform(side,1);
                g.DrawPath(halo,pinna); g.FillPath(ear,pinna);g.FillPath(lining,inside);
                g.Restore(save);
            }
            g.DrawPath(halo,head); Face(Pose.Portrait(0,1));
        }
        public void Dispose() { foreach(IDisposable item in owned) item.Dispose(); }
    }
}
