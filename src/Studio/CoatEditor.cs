using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Shapes;
using Microsoft.Win32;
using Forms=System.Windows.Forms;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        // A dialog works on a value copy. Cancel never mutates the current
        // project or creates a personal item. Modify uses normal Save As rules.
        void EditCoat()
        {
            if(scene!=0 || !Feline)throw new InvalidDataException("手绘外观需要 2D 或 3D 猫。");
            var editor=new CoatEditor(win,pet,is3D,PreviewOptions.CatRig);
            if(editor.Page.ShowDialog()!=true || !editor.Changed)return;
            var draft=editor.Draft;
            pet.Body=draft.Body;pet.Inner=draft.Inner;pet.Iris=draft.Iris;pet.Coat=draft.Coat;
            Modify();
            Sync();
        }

        // Flat exchange file follows the existing .pet.json convention.
        // It has no model, scripts, paths or global settings.
        internal sealed class CoatFile
        {
            public int Version=1;
            public string Body,Inner,Iris,Coat;
            internal static CoatFile From(Pet p)
            {
                return new CoatFile{Body=p.Body,Inner=p.Inner,Iris=p.Iris,Coat=CoatStyle.Write(CoatStyle.Read(p.Coat))};
            }
            internal static Pet Apply(Pet source,string text)
            {
                var data=Packs.ObjectMap(text,typeof(CoatFile));
                if(Packs.Field<int>(data,"Version")!=1)throw new InvalidDataException("外观文件版本需要为 1。");
                var item=source.Copy();
                item.Body=Packs.Field<string>(data,"Body");
                item.Inner=Packs.Field<string>(data,"Inner");
                item.Iris=Packs.Field<string>(data,"Iris");
                if(!new[]{item.Body,item.Inner,item.Iris}.All(CoatStyle.ColorCode))
                    throw new InvalidDataException("请使用 #RRGGBB 配色。");
                item.Coat=CoatStyle.Write(CoatStyle.Read(Packs.Field<string>(data,"Coat")));
                return item;
            }
        }

        internal sealed class CoatEditor
        {
            internal readonly Window Page;
            internal Pet Draft {get; private set;}
            internal bool Changed {get{return history[index].Coat!=initial.Coat ||
                Draft.Body!=initial.Body || Draft.Inner!=initial.Inner || Draft.Iris!=initial.Iris;}}
            readonly Pet initial;
            readonly bool model;
            readonly string rig;
            readonly List<Pet> history=new List<Pet>();
            readonly List<Action> updates=new List<Action>();
            readonly Canvas ink,marks;
            readonly List<int> points=new List<int>();
            CoatStyle style;
            int index,available;
            string area="face", pigment="#FFCD83";
            bool refreshing,erase;
            Polyline live;
            readonly string[] quick={"#FFF8EE","#FFCD83","#FF938E","#93DEBF","#83B6F5","#B69BDF","#242431"};

            T Find<T>(string name) where T:class {return (T)Page.FindName(name);}
            Button ButtonOf(string name){return Find<Button>(name);}
            void Bind(string key,Action action){ButtonOf(key).Click+=(s,e)=>Run(action);}
            void Run(Action action)
            {
                try {action();}
                catch(Exception error){MessageBox.Show(Page,error.Message,"外观画室",MessageBoxButton.OK,MessageBoxImage.Warning);}
            }
            internal CoatEditor(Window owner,Pet source,bool cat3D,string rigJson)
            {
                Page=(Window)LoadPanel("CoatWindow.xaml");
                if(owner!=null){
                    if(owner.IsLoaded)Page.Owner=owner;
                    Page.Resources.MergedDictionaries.Add(owner.Resources);
                }
                Page.MaxHeight=Math.Max(490,SystemParameters.WorkArea.Height-12);
                Page.MaxWidth=Math.Max(680,SystemParameters.WorkArea.Width-12);
                Draft=source.Copy();model=cat3D;rig=rigJson;
                style=CoatStyle.Read(Draft.Coat);
                Draft.Coat=CoatStyle.Write(style);
                initial=Draft.Copy();
                history.Add(initial);
                ink=Find<Canvas>("InkArea");
                marks=Find<Canvas>("Marks");
                Find<TextBlock>("TitlePet").Text=source.Name+"    /    "+(model?"3D":"2D");
                Swatch("毛色",()=>Draft.Body,value=>Draft.Body=value);
                Swatch("内耳",()=>Draft.Inner,value=>Draft.Inner=value);
                Swatch("虹膜",()=>Draft.Iris,value=>Draft.Iris=value);
                Swatch("鼻子",()=>style.Nose,value=>style.Nose=value);
                Swatch("项圈",()=>style.Collar,value=>style.Collar=value);
                Trait("瞳孔",new[]{"圆瞳","竖瞳"},new[]{"round","slit"},()=>style.Eyes,value=>style.Eyes=value);
                Trait("头饰",new[]{"无","小花","皇冠"},new[]{"none","flower","crown"},()=>style.Hat,value=>style.Hat=value);
                Trait("挂饰",new[]{"无","铃铛","蝴蝶结"},new[]{"none","bell","bow"},()=>style.Charm,value=>style.Charm=value);
                foreach(var shade in quick){
                    var dot=new Button{Background=Color(shade),Width=22,Height=22,Margin=new Thickness(2),Padding=new Thickness(0),ToolTip=shade};
                    System.Windows.Automation.AutomationProperties.SetName(dot,"笔色 "+shade);
                    dot.Click+=(s,e)=>BrushColor(shade);
                    Find<StackPanel>("Palette").Children.Add(dot);
                }
                Bind("Face",()=>Select("face"));Bind("Body",()=>Select("body"));
                Bind("Undo",()=>Restore(-1));Bind("Redo",()=>Restore(1));
                Bind("ClearLayer",()=>{style.Strokes=style.Strokes.Where(s=>s.Area!=area).ToArray();Commit();});
                Bind("BrushColor",()=>Choose(pigment,BrushColor));
                Bind("Erase",()=>{erase=!erase;BrushState();});
                Bind("ExportCoat",Export);Bind("ImportCoat",ImportFile);
                Bind("Apply",()=>Page.DialogResult=true);
                Find<Slider>("BrushSize").ValueChanged+=(s,e)=>Find<TextBlock>("BrushValue").Text=Width.ToString();
                Find<TextBlock>("BrushValue").Text=Width.ToString();
                Page.PreviewKeyDown+=(s,e)=>{
                    if(Keyboard.Modifiers!=ModifierKeys.Control || ink.IsMouseCaptured)return;
                    if(e.Key==Key.Z || e.Key==Key.Y){Run(()=>Restore(e.Key==Key.Z?-1:1));e.Handled=true;}
                };
                ink.MouseLeftButtonDown+=(s,e)=>Begin(e.GetPosition(ink));
                ink.MouseMove+=(s,e)=>{if(live!=null)PointAt(e.GetPosition(ink));};
                ink.MouseLeftButtonUp+=(s,e)=>{if(live!=null){PointAt(e.GetPosition(ink));ink.ReleaseMouseCapture();}};
                ink.LostMouseCapture+=(s,e)=>Run(Finish);
                Select(area);
                BrushState();
                Update();
            }

            void Swatch(string title,Func<string> read,Action<string> write)
            {
                var panel=new StackPanel{Margin=new Thickness(3,0,3,0)};
                var b=new Button{Height=26,Padding=new Thickness(0)};
                b.Click+=(s,e)=>Run(()=>Choose(read(),value=>{write(value);Commit();}));
                System.Windows.Automation.AutomationProperties.SetName(b,title);
                updates.Add(()=>{b.Background=Color(read());b.ToolTip=title+"  "+read();});
                panel.Children.Add(b);
                panel.Children.Add(new TextBlock{Text=title,HorizontalAlignment=HorizontalAlignment.Center,FontSize=12,Margin=new Thickness(0,4,0,0)});
                Find<UniformGrid>("Swatches").Children.Add(panel);
            }
            void Trait(string title,string[] labels,string[] keys,Func<string> read,Action<string> write)
            {
                var row=new DockPanel{Margin=new Thickness(0,0,0,8)};
                row.Children.Add(new TextBlock{Text=title,Width=50,VerticalAlignment=VerticalAlignment.Center});
                var list=new ComboBox{ItemsSource=labels};
                System.Windows.Automation.AutomationProperties.SetName(list,title);
                list.SelectionChanged+=(s,e)=>{
                    if(!refreshing && list.SelectedIndex>=0)Run(()=>{write(keys[list.SelectedIndex]);Commit();});
                };
                updates.Add(()=>list.SelectedIndex=Array.IndexOf(keys,read()));
                row.Children.Add(list);
                Find<StackPanel>("Traits").Children.Add(row);
            }
            void Choose(string current,Action<string> done)
            {
                using(var picker=new Forms.ColorDialog{Color=System.Drawing.ColorTranslator.FromHtml(current),FullOpen=true}){
                    if(picker.ShowDialog()==Forms.DialogResult.OK)done("#"+(picker.Color.ToArgb() & 0xffffff).ToString("X6"));
                }
            }
            void BrushColor(string color){pigment=color;erase=false;BrushState();}
            void BrushState()
            {
                ButtonOf("BrushColor").Background=Color(pigment);
                ButtonOf("BrushColor").ToolTip="自选笔色  "+pigment;
                ink.Cursor=erase?Cursors.Hand:Cursors.Cross;
                Pick(ButtonOf("Erase"),erase);
                Notice(erase?"单击移除整笔":"在色块上绘制，松开后预览。");
            }
            void Notice(string content){Find<TextBlock>("Note").Text=content;}
            int Width {get{return (int)Math.Round(Find<Slider>("BrushSize").Value);}}
            void Select(string kind)
            {
                area=kind;
                bool face=area=="face";
                var patch=Find<Viewbox>("Patch");
                patch.Width=face?300:370;patch.Height=face?234:192;
                Canvas.SetLeft(patch,(390-patch.Width)/2);
                Canvas.SetTop(patch,face?39:45);
                Find<Grid>("Ears").Visibility=Find<Canvas>("Guide").Visibility=face?Visibility.Visible:Visibility.Collapsed;
                Find<TextBlock>("SideNote").Text=face?"":"尾根　　　　　两侧共用　　　　　前肩";
                Pick(ButtonOf("Face"),face);
                Pick(ButtonOf("Body"),!face);
                Redraw();
            }
            void Update()
            {
                refreshing=true;
                try{
                    foreach(var update in updates)update();
                    ink.Background=Find<System.Windows.Shapes.Path>("Outer").Fill=Color(Draft.Body);
                    Find<System.Windows.Shapes.Path>("Inner").Fill=Color(Draft.Inner);
                    Find<Ellipse>("Nose").Fill=Color(style.Nose);
                    for(int i=1;i<=2;i++){
                        Find<Ellipse>("Iris"+i).Fill=Color(Draft.Iris);
                        var eye=Find<Ellipse>("Pupil"+i);
                        eye.Width=style.Eyes=="slit"?7:21;
                        Canvas.SetLeft(eye,(i==1?24:76)-eye.Width/2);
                    }
                    Redraw();
                    ButtonOf("Undo").IsEnabled=index>0;
                    ButtonOf("Redo").IsEnabled=index+1<history.Count;
                    ButtonOf("Apply").IsEnabled=Changed;
                    Find<Image>("Result").Source=Stage.Portrait(Draft,0,0,model,rig,3);
                }finally{refreshing=false;}
            }
            void Commit()
            {
                Draft.Coat=CoatStyle.Write(style);
                var item=history[index];
                if(item.Coat==Draft.Coat && item.Body==Draft.Body && item.Inner==Draft.Inner && item.Iris==Draft.Iris)return;
                history.RemoveRange(index+1,history.Count-index-1);
                history.Add(Draft.Copy());
                if(history.Count>65)history.RemoveAt(0);
                index=history.Count-1;
                Update();
            }
            void Restore(int direction)
            {
                int next=index+direction;
                if(next<0 || next>=history.Count)return;
                index=next;
                Draft=history[index].Copy();
                style=CoatStyle.Read(Draft.Coat);
                Update();
            }
            Polyline Line(string shade,int width)
            {
                var line=new Polyline{Stroke=Color(shade),StrokeThickness=width,StrokeLineJoin=PenLineJoin.Round,
                    StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round};
                marks.Children.Add(line);
                return line;
            }
            void Redraw()
            {
                marks.Children.Clear();
                int count=0;
                foreach(var stroke in style.Strokes.Where(s=>s.Area==area)){
                    count++;
                    var line=Line(stroke.Ink,stroke.Size);
                    line.Tag=stroke;
                    for(int j=0;j<stroke.XY.Length;j+=2)line.Points.Add(new Point(stroke.XY[j],stroke.XY[j+1]));
                    if(line.Points.Count==1)line.Points.Add(line.Points[0]+new Vector(.01,0));
                }
                Find<TextBlock>("Count").Text=count+" 笔";
                ButtonOf("ClearLayer").IsEnabled=count>0;
            }
            // Keep raw input on the dispatcher. Only committed edits create a
            // new renderer snapshot, never each pointer event while drawing.
            void Begin(Point pt)
            {
                if(erase){
                    foreach(var line in marks.Children.OfType<Polyline>().Reverse()){
                        if(!line.RenderedGeometry.StrokeContains(new Pen(Brushes.Black,line.StrokeThickness+2){StartLineCap=PenLineCap.Round,EndLineCap=PenLineCap.Round},pt))continue;
                        style.Strokes=style.Strokes.Where(a=>a!=line.Tag).ToArray();
                        Commit();break;
                    }
                    return;
                }
                available=CoatStyle.MaxPoints-style.Strokes.Sum(stroke=>stroke.XY.Length/2);
                if(style.Strokes.Length>=CoatStyle.MaxStrokes || available==0){Notice("画面已满，请先擦除部分笔画。");return;}
                if(!ink.CaptureMouse())return;
                points.Clear();live=Line(pigment,Width);PointAt(pt);
            }
            void PointAt(Point p)
            {
                if(points.Count/2>=available){Notice("点数已达上限。");return;}
                int x=(int)Math.Max(0,Math.Min(100,Math.Round(p.X)));
                int y=(int)Math.Max(0,Math.Min(100,Math.Round(p.Y)));
                if(points.Count>0 && points[points.Count-2]==x && points[points.Count-1]==y)return;
                points.Add(x);points.Add(y);live.Points.Add(new Point(x,y));
            }
            void Finish()
            {
                if(live==null)return;
                live=null;
                if(points.Count==0)return;
                AppendStroke(points.ToArray());
            }
            internal void AppendStroke(int[] coords)
            {
                var line=new CoatStroke{Area=area,Ink=pigment,Size=Width,XY=coords};
                style.Strokes=style.Strokes.Concat(new[]{line}).ToArray();
                Commit();
            }
            void ImportFile()
            {
                var picker=new OpenFileDialog{Title="导入外观",Filter="外观配置|*.coat.json|JSON|*.json"};
                if(picker.ShowDialog(Page)!=true)return;
                var next=CoatFile.Apply(Draft,Packs.ReadText(picker.FileName,64*1024));
                style=CoatStyle.Read(next.Coat);
                Draft=next; Commit();
            }
            void Export()
            {
                var picker=new SaveFileDialog{Title="导出外观",Filter="外观配置|*.coat.json",DefaultExt=".coat.json",FileName=Draft.Name+".coat.json"};
                if(picker.ShowDialog(Page)==true){
                    Packs.WriteJson(picker.FileName,CoatFile.From(Draft));
                    Notice("外观已导出。");
                }
            }
        }
    }
}
