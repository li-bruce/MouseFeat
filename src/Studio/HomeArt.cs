using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media;

namespace MouseFeat
{
    // A static panoramic illustration. The cat and its target are composited
    // separately from the native preview so each workshop shows its own art.
    internal sealed class HomeArt
    {
        readonly DrawingContext pen;
        readonly Dictionary<string,Brush> inks=new Dictionary<string,Brush>();
        HomeArt(DrawingContext drawing){pen=drawing;}
        internal static Brush Landscape()
        {
            var scene=new DrawingGroup();
            using(var c=scene.Open()){
                c.PushClip(new RectangleGeometry(new Rect(0,0,948,336)));
                new HomeArt(c).Paint();
                c.Pop();
            }
            var art=new DrawingBrush(scene){Stretch=Stretch.Fill,ViewboxUnits=BrushMappingMode.Absolute,Viewbox=new Rect(0,0,948,336)};
            art.Freeze();
            return art;
        }
        Brush Ink(string hex)
        {
            Brush brush;
            if(!inks.TryGetValue(hex,out brush)){
                brush=(Brush)new BrushConverter().ConvertFromString("#"+hex);
                brush.Freeze();inks.Add(hex,brush);
            }
            return brush;
        }
        void Fill(string hex,string path){pen.DrawGeometry(Ink(hex),null,Geometry.Parse(path));}
        void Line(string hex,double thickness,string path)
        {
            var stroke=new Pen(Ink(hex),thickness){StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round,LineJoin=PenLineJoin.Round};
            pen.DrawGeometry(null,stroke,Geometry.Parse(path));
        }
        void Oval(string hex,double x,double y,double rx,double ry)
        {
            pen.DrawEllipse(Ink(hex),null,new Point(x,y),rx,ry);
        }
        void Stamp(double x,double y,double size,double angle,Action paint)
        {
            var m=Matrix.Identity;m.Scale(size,size);m.Rotate(angle);m.Translate(x,y);
            pen.PushTransform(new MatrixTransform(m));paint();pen.Pop();
        }
        void Cloud()
        {
            Fill("B0FFF8E7","M0 0 Q11 -5 24 -4 Q34 -15 49 -10 C60 -35 89 -27 92 -14 Q112 -19 121 -6 Q134 -7 151 0 Z");
            Oval("99FFF8EB",-8,4,19,1.5);Oval("99FFF8EB",118,6,34,1.5);
        }
        void Bird(){Line("865A56",2.6,"M0 0 Q7 0 10 6 Q13 -1 21 -3");}
        void Sail()
        {
            Fill("FFF5DF","M0 0 L0 -35 L-20 0 Z M3 -25 L3 0 L13 0 Z");
            Fill("AE6456","M-22 3 H15 L9 8 H-15Z");
            Oval("99FFF3DC",0,12,23,1.2);
        }
        void Plant(string color)
        {
            Line(color,2.5,"M0 0 Q-12 -40 5 -96");
            for(int i=0;i<7;i++){
                double y=-15-i*10,x=5*Math.Pow(i/6.0,2)-5;
                Stamp(x,y,1-i*.065,i%2==0?33:-55,()=>Fill(color,"M0 0 Q-14 -17 3 -37 Q12 -11 0 0Z"));
            }
        }
        void Daisy()
        {
            for(int i=0;i<6;i++)Stamp(0,0,1,i*60,()=>Oval("FFF5CB",0,-6,2.6,5));
            Oval("F5A849",0,0,3.5,3.5);
        }
        void Paint()
        {
            var sky=new LinearGradientBrush{StartPoint=new Point(.65,0),EndPoint=new Point(.65,.84)};
            sky.GradientStops.Add(new GradientStop(Color.FromRgb(255,179,132),0));
            sky.GradientStops.Add(new GradientStop(Color.FromRgb(255,217,154),.55));
            sky.GradientStops.Add(new GradientStop(Color.FromRgb(255,237,194),1));
            pen.DrawRectangle(sky,null,new Rect(0,0,948,336));

            Oval("29FFF4D0",725,136,156,156);
            Oval("49FFF6D2",725,136,132,132);
            Oval("FFF4C7",725,136,112,112);
            Stamp(409,95,1.04,0,Cloud);Stamp(752,99,.82,0,Cloud);
            Stamp(558,46,.52,0,Cloud);Stamp(303,157,.64,0,Cloud);
            Stamp(503,53,.69,-9,Bird);Stamp(537,73,.46,9,Bird);Stamp(551,27,.49,-8,Bird);
            Fill("F2AB82","M153 226 C288 193 300 109 419 155 S550 180 579 185 Q611 188 644 214 V238 H153Z");
            Fill("DF9080","M167 225 Q268 138 343 179 T498 210 L520 228 H167Z");
            Fill("F0A07D","M715 212 Q741 187 779 186 C831 181 847 121 949 117 V239 H715Z");
            Fill("C6837A","M790 225 Q835 202 874 170 Q909 141 948 154 V242 Z");
            Fill("F8C59C","M270 215 H948 V305 H270Z");
            foreach(var row in new[]{new[]{710,218,86},new[]{739,226,70},new[]{720,231,41},new[]{743,237,49},new[]{528,247,50},new[]{462,233,24},new[]{647,258,81}})
                Oval("FFF0CB",row[0],row[1],row[2],1.5);
            Stamp(504,232,.66,0,Sail);Stamp(560,222,.32,0,Sail);
            Fill("858887","M282 213 Q340 119 427 199 Q434 210 467 218 H282Z");
            Fill("84747C","M775 244 Q788 227 816 222 Q878 208 891 187 L948 169 V264 Z");
            Fill("5C6E71","M801 255 Q831 220 845 223 Q860 208 881 213 Q913 175 948 193 V287Z");
            Fill("808378","M156 275 Q238 247 272 255 Q310 219 361 230 Q379 211 431 233 Q465 225 498 268 V295Z");
            for(int i=0;i<6;i++)Stamp(376+i*12,250-i*2,.42+.16*Math.Sin(i*3.6),-22+i*9,()=>Plant("788373"));

            // Broad curved wall, tile lip and a small contact shadow.
            Fill("FFE1B2","M-10 289 Q415 237 970 264 V345 H-10Z");
            Fill("E9A276","M60 306 Q504 264 970 284 V345 H45Z");
            Fill("C67960","M70 312 Q504 271 970 290 V345 H45Z");
            Fill("E69873","M68 319 Q499 278 970 297 V345 H60Z");
            Line("BB6C58",1.4,"M464 256 L399 287 V338 M585 255 L556 282 V338 M730 256 L738 281 V338 M838 260 L890 287");
            Line("FFEFCB",2,"M353 278 Q596 261 907 276");
            Oval("36A75C45",668,264,127,9);Oval("24A75C45",666,263,78,5);
            // Warm paper beneath the heading makes the type legible even at small DPI.
            var wash=new LinearGradientBrush{StartPoint=new Point(0,0),EndPoint=new Point(.58,0)};
            var paper=Color.FromRgb(255,237,210);
            wash.GradientStops.Add(new GradientStop(paper,0));
            wash.GradientStops.Add(new GradientStop(Color.FromArgb(249,255,236,208),.43));
            wash.GradientStops.Add(new GradientStop(Color.FromArgb(186,255,233,199),.65));
            wash.GradientStops.Add(new GradientStop(Color.FromArgb(0,255,233,199),1));
            pen.DrawRectangle(wash,null,new Rect(0,0,948,336));
            // Foreground branches with small cream and yellow blossoms.
            Stamp(953,302,1.27,-18,()=>Plant("374E50"));
            Stamp(916,325,1.06,-43,()=>Plant("536D60"));
            Stamp(854,365,.94,-52,()=>Plant("754E51"));
            Stamp(884,338,.78,-18,()=>Plant("425956"));
            Stamp(946,352,1.07,-52,()=>Plant("263D44"));
            Stamp(872,258,.9,0,Daisy);Stamp(911,228,.66,20,Daisy);Stamp(891,281,.72,20,Daisy);
            Stamp(826,305,.63,0,Daisy);Stamp(904,313,1,7,Daisy);
            Stamp(951,-9,.93,50,()=>Plant("516859"));
            Stamp(959,1,1,132,()=>Plant("435E58"));
            Stamp(956,15,1.13,184,()=>Plant("3F5550"));
            Stamp(917,-9,.74,207,()=>Plant("68806A"));
            Stamp(879,-15,.78,241,()=>Plant("607564"));
            Stamp(-10,341,.82,29,()=>Plant("CB8A63"));
            Stamp(24,357,.59,51,()=>Plant("A57B5A"));
            Stamp(50,321,.76,18,Daisy);
        }
    }
}
