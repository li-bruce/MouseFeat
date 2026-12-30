using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media;

namespace MouseFeat
{
    // One frozen drawing per shortcut. The cards can scale with the window
    // without allocating bitmaps or starting another preview/render loop.
    internal static class ShortcutArt
    {
        static readonly ImageSource library=Draw(Folder);
        static readonly ImageSource create=Draw(Clapper);
        static readonly ImageSource ai=Draw(Pencil);
        internal static ImageSource Picture(string kind)
        {
            switch(kind){
                case "library":return library;
                case "create":return create;
                case "ai":return ai;
                default:throw new ArgumentOutOfRangeException("kind");
            }
        }

        static ImageSource Draw(Action<Ink> paint)
        {
            var group=new DrawingGroup();
            using(var dc=group.Open()){
                dc.DrawRectangle(Brushes.Transparent,null,new Rect(0,0,128,92));
                paint(new Ink(dc));
            }
            var picture=new DrawingImage(group);
            picture.Freeze();
            return picture;
        }

        sealed class Ink
        {
            readonly DrawingContext dc;
            readonly Dictionary<string,Brush> palette=new Dictionary<string,Brush>();
            internal Ink(DrawingContext context){dc=context;}
            Brush Fill(string color)
            {
                if(color==null)return null;
                Brush brush;
                if(!palette.TryGetValue(color,out brush)){
                    brush=new SolidColorBrush((Color)ColorConverter.ConvertFromString("#"+color));
                    palette.Add(color,brush);
                }
                return brush;
            }
            Pen Line(string color,double size)
            {
                return color==null?null:new Pen(Fill(color),size){
                    LineJoin=PenLineJoin.Round,StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round};
            }
            internal void Path(string path,string color,string edge=null,double size=1.5)
            {
                dc.DrawGeometry(Fill(color),Line(edge,size),Geometry.Parse(path));
            }
            internal void Stroke(string path,string color,double size=1.5){Path(path,null,color,size);}
            internal void Oval(double x,double y,double rx,double ry,string color,string edge=null,double size=1.5)
            {
                dc.DrawEllipse(Fill(color),Line(edge,size),new Point(x,y),rx,ry);
            }
            internal void Rotate(double angle,double x,double y){dc.PushTransform(new RotateTransform(angle,x,y));}
            internal void Pop(){dc.Pop();}
            internal void Spark(double x,double y,double r,string color,string edge=null)
            {
                dc.PushTransform(new TranslateTransform(x,y));
                dc.PushTransform(new ScaleTransform(r/10,r/10));
                Path("M0,-10 C1,-3 3,-1 8,0 C3,1 1,3 0,10 C-1,3 -3,1 -8,0 C-3,-1 -1,-3 0,-10 Z",
                    color,edge,11/r);
                Pop();Pop();
            }
        }

        static void Folder(Ink d)
        {
            const string line="69452C", fur="282638";
            d.Oval(65,81,45,5,"32A96A2B");
            // Back pocket, tab and loose sheets.
            d.Path("M21,75 L15,32 Q14,27 19,26 L38,24 Q41,24 44,27 L49,31 L93,27 Q98,27 99,32 L104,73 Q104,77 99,78 L27,80 Q22,80 21,75 Z",
                "ECA145",line);
            d.Path("M24,64 L20,38 Q20,35 23,35 L92,23 Q96,22 96,27 L100,54 Z","FFF9E9","936437",1.2);
            d.Path("M83,35 L97,34 L96,41 L85,44 Z","E9C587");
            d.Stroke("M19,31 L35,29","FFDD85",2);
            d.Rotate(-6,63,38);
            // Two pointed ears and a single curved cheek silhouette.
            d.Path("M35,38 Q35,34 37,31 Q35,20 39,11 Q41,8 44,11 L55,20 Q63,18 71,20 L83,11 Q86,9 87,13 Q90,20 88,32 Q92,38 91,45 Q89,58 64,59 Q36,58 35,44 Z",
                fur,"211E29");
            d.Path("M40,28 Q39,20 41,15 Q45,16 50,22 Z M76,22 L84,15 Q86,19 85,28 Z","E79489");
            d.Path("M44,29 Q53,20 66,22 Q57,23 53,27 Q54,24 51,26 Z","4D485A");
            foreach(int eye in new[]{51,75}){
                d.Oval(eye,37,7.1,7.8,"F9D37C");
                d.Oval(eye+.6,36.6,4.8,6.4,"181724");
                d.Oval(eye+2,34,1.9,2,"FFFFFF");
                d.Oval(eye-1,38.5,.8,.8,"FFF9EB");
            }
            d.Path("M61,41 Q63,40 65,41 Q63,45 61,41 Z","F79B90");
            d.Stroke("M63,43 Q61,47 58,44 M63,43 Q65,47 68,44","F5D0AD",1.05);
            d.Oval(43,44,3,1.4,"AB6B78");d.Oval(83,44,3,1.4,"AB6B78");
            d.Stroke("M41,42 L29,39 M41,45 L27,46 M85,42 L97,39 M85,45 L99,46",fur,1.2);
            d.Pop();
            // Folded front flap and paws resting on the edge.
            d.Path("M21,75 L26,54 Q27,50 31,50 L106,44 Q112,44 110,50 L104,73 Q103,78 98,78 L27,81 Q20,81 21,75 Z",
                "FFCB5C",line);
            d.Path("M24,76 Q47,78 79,70 Q97,66 108,50 L103,73 Q102,77 98,77 L27,80 Q23,80 24,76 Z","F5B447");
            d.Stroke("M29,56 Q29,53 33,53 L101,47","FFF2AE",2);
            d.Path("M78,63 L94,62 L93,69 L77,70 Z","FFF4D3","996630",1.05);
            d.Stroke("M81,66 L90,65.5","CF8E39",1.2);
            foreach(int x in new[]{45,80}){
                int y=x==45?51:48;
                d.Oval(x+1,y+2,7,5.3,"45A8672D");
                d.Oval(x,y,6.7,5.6,fur);
                d.Oval(x-2,y-1,2.7,1.2,"494459");
            }
            d.Spark(17,16,6.5,"FFBC42","B3722B");
            d.Spark(110,26,8,"FFFDFC","B3722B");
            d.Oval(119,17,2,2,"D89139");
        }

        static void Clapper(Ink d)
        {
            const string line="284344";
            d.Oval(65,81,48,5,"323C7D75");
            // Two overlapping film stills.
            d.Rotate(13,89,46);
            d.Path("M65,27 H110 Q114,27 114,31 V65 Q114,69 110,69 H65 Z","89C9C1",line);
            d.Path("M66,21 H108 Q112,21 112,25 V61 Q112,65 108,65 H66 Z","FAFCED",line);
            d.Path("M72,26 H107 V55 H72 Z","A6DAD6","427073",1);
            d.Oval(99,34,4,4,"FFE193");
            d.Path("M75,54 L91,38 L98,45 L102,41 L107,47 L107,55 H75 Z","579F94");
            d.Pop();
            d.Rotate(-5,53,53);
            d.Path("M21,35 H90 V73 Q90,78 85,78 H26 Q21,78 21,73 Z","67BEB4",line,1.8);
            d.Path("M22,42 H89 V48 L22,51 Z","45988F");
            d.Path("M22,73 Q65,78 89,56 V73 Q89,77 85,77 H26 Q22,77 22,73 Z","4BA89C");
            d.Path("M21,32 H91 V43 H21 Z","293942",line);
            d.Path("M25,33 H34 L40,42 H31 Z M43,33 H52 L58,42 H49 Z M61,33 H70 L76,42 H67 Z M79,33 H88 L90,36 V42 H85 Z","FFF8E5");
            d.Rotate(-10,21,32);
            d.Path("M20,21 H87 Q90,21 90,24 V32 H20 Q18,32 18,30 V23 Q18,21 20,21 Z","293942",line);
            d.Path("M26,22 H35 L29,31 H20 Z M44,22 H53 L47,31 H38 Z M62,22 H71 L65,31 H56 Z M80,22 H89 L83,31 H74 Z","FFF8E5");
            d.Pop();
            d.Oval(23,32,5.4,5.4,"93D4C9",line);
            d.Oval(23,32,1.9,1.9,line);
            d.Path("M47,49 Q47,47 49,48 L61,54 Q63,55 61,57 L49,63 Q47,64 47,62 Z","FFF9DF",line,1.25);
            d.Stroke("M29,69 H81",line,1.3);
            foreach(int x in new[]{33,55,77}){
                d.Rotate(45,x,69);
                d.Path("M"+(x-3)+",66 h6 v6 h-6 Z",x==55?"FFC75E":"FFFBDF",line,1.05);
                d.Pop();
            }
            d.Pop();
            d.Stroke("M10,43 L15,43 M11,34 L15,36","448A83",2.1);
            d.Spark(106,13,7,"FFCE62","896231");
            d.Spark(114,72,5,"FFFDF7","508B84");
        }

        static void Pencil(Ink d)
        {
            const string line="46365C";
            d.Oval(69,82,43,4,"2C695298");
            // The trail passes behind the pencil, then curls back in front.
            d.Stroke("M28,73 C-1,61 18,38 45,49 C63,57 52,73 35,64 C14,51 61,24 98,34 C127,41 121,57 105,65",
                "936BC3",1.9);
            d.Stroke("M15,50 Q19,41 32,40 M57,32 L62,30 M110,61 L114,57","C2A5E0",1.5);
            d.Rotate(-43,31,75);
            d.Path("M31,75 L51,65 H109 Q115,65 115,71 V79 Q115,85 109,85 H51 Z","C1A1EE",line,1.8);
            d.Path("M51,65.9 H94 V71 H51 Z","E4CEFB");
            d.Path("M51,79 H94 V84.2 H51 Z","9471CA");
            d.Path("M32,75 L51,65.8 Q55,69 52,72 Q55,75 52,78 Q55,82 51,84.2 Z","FFDB9D");
            d.Path("M31,75 L39,71 Q42,75 39,79 Z",line);
            d.Stroke("M51,65 Q55,69 52,72 Q55,75 52,78 Q55,82 51,85",line,1.2);
            d.Stroke("M57,71 H86 M57,79 H86","7855AA",1.15);
            d.Path("M103,65 H109 Q115,65 115,71 V79 Q115,85 109,85 H103 Z","E694A5",line);
            d.Stroke("M107,69 H110","FFD5D9",2.6);
            d.Path("M92,65 H102 V85 H92 Z","FFCE62",line);
            d.Stroke("M96,68 V78","FFF0BD",2.1);
            d.Pop();
            d.Stroke("M28,73 C50,83 82,77 97,69","946BC1",1.9);
            d.Spark(39,24,16,"FFCF5E","74502E");
            d.Stroke("M38,19 Q37,23 34,24","FFF8C5",1.9);
            d.Spark(16,22,6.4,"FFFDF9","8961B1");
            d.Spark(98,57,13,"FFDB7B","74502E");
            d.Spark(74,65,6.5,"FFFFFF","76589D");
            d.Oval(57,13,2.5,2.5,"A987CF");
            d.Oval(113,31,2.1,2.1,"D89C37");
            d.Oval(103,66,1.6,1.6,"936BC3");
        }
    }
}
