using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;
using Microsoft.Win32;

namespace MouseFeat
{
    // The only model being edited is the procedural ink cat. A missing clip
    // keeps the procedural animation, and an empty string clears the rig.
    internal sealed class RigEditor
    {
        internal const int MaxBytes=32768;
        const int MaxFrames=16;
        static readonly string[] Motions=Clips.AllStates;
        static readonly string[] Titles=new[]{"待机","小步慢跑","大步狂奔","探爪","拖动","追尾","摇晃","蜷睡","追赶","加速","传送门"}.Concat(Clips.FreeTitles).ToArray();
        static readonly string[] FreeHints={
            "张望 · 2.4 秒。先抬头，身体稍后跟上，尾尖慢半拍回摆。",
            "伸懒腰 · 2 秒。前腿向前，肩背压低，停一拍后收回。",
            "洗脸 · 2.4 秒。先抬爪，再低头，两次轻擦后放下。",
            "扑玩 · 1.6 秒。蓄力、伸爪、落地，末帧接回放松姿态。"
        };
        static readonly string[] Shapes={"body","legs","tail"};
        static readonly string[] Bones={"head","spine","front","back","sway"};
        static readonly int[] Limits={30,20,40,40,60};
        static readonly string[] Labels={"躯干","腿长","尾长","抬头","仰身","前腿","后腿","摆尾"};
        static readonly Brush Leaf=new SolidColorBrush(Color.FromRgb(19,105,90));
        static readonly Brush Pale=new SolidColorBrush(Color.FromRgb(204,227,219));
        static readonly Brush Warning=new SolidColorBrush(Color.FromRgb(158,68,49));

        sealed class Rig
        {
            public readonly double[] Scale={1,1,1};
            public readonly Dictionary<string,List<double[]>> Clips=new Dictionary<string,List<double[]>>();
            public bool IsDefault { get { return Clips.Count==0 && Scale.All(v=>v==1); } }

            // Resolve in the same order as native/src/rig.rs. Materialize a
            // copy only if an inherited frame is changed.
            public string Source(string key)
            {
                while(!Clips.ContainsKey(key)) {
                    switch(key) {
                        case "boost": key="chase"; break;
                        case "chase": key="run"; break;
                        case "run": key="walk"; break;
                        case "portal": key="click"; break;
                        default: return null;
                    }
                }
                return key;
            }

            public string Json()
            {
                var obj=new Dictionary<string,object>{{"version",1}};
                for(int i=0;i<Shapes.Length;i++) obj.Add(Shapes[i],Scale[i]);
                var clips=new Dictionary<string,object>();
                foreach(string key in Motions) {
                    List<double[]> frames;
                    if(!Clips.TryGetValue(key,out frames))continue;
                    var items=new List<Dictionary<string,double>>();
                    foreach(var f in frames) {
                        var frame=new Dictionary<string,double>();
                        for(int j=0;j<Bones.Length;j++) if(f[j]!=0)frame.Add(Bones[j],f[j]);
                        items.Add(frame);
                    }
                    clips.Add(key,items);
                }
                obj.Add("clips",clips);
                return new JavaScriptSerializer{RecursionLimit=8,MaxJsonLength=MaxBytes}.Serialize(obj);
            }
        }

        // Strict, bounded numeric JSON for a fixed four-level document. Reject
        // duplicate keys, unknown names and nested data before allocation.
        sealed class Reader
        {
            readonly string text;
            int pos;
            static readonly Regex Numeric=new Regex(@"\G-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?",RegexOptions.CultureInvariant);

            public Reader(string json)
            {
                if(json==null || Encoding.UTF8.GetByteCount(json)>MaxBytes)
                    throw new InvalidDataException("请使用不超过 32 KiB 的 UTF-8 关节文件。");
                text=json;
            }
            void Space()
            {
                while(pos<text.Length && " \t\n\r".IndexOf(text[pos])>=0)pos++;
            }
            bool Take(char c)
            {
                Space();
                if(pos==text.Length || text[pos]!=c)return false;
                pos++;return true;
            }
            void Need(char c)
            {
                if(!Take(c))throw new InvalidDataException("关节文件的第 "+(pos+1)+" 个字符附近缺少 "+c+"。");
            }
            void Object(Action<string> read)
            {
                Need('{');
                if(Take('}'))return;
                var keys=new HashSet<string>();
                do {
                    Need('"');
                    int begin=pos;
                    while(pos<text.Length && text[pos]>='a' && text[pos]<='z')pos++;
                    if(pos-begin>10 || begin==pos)throw new InvalidDataException("请检查关节文件的字段名。");
                    string key=text.Substring(begin,pos-begin);
                    if(pos==text.Length || text[pos++]!='"')throw new InvalidDataException("字段名只使用小写英文字母。");
                    if(!keys.Add(key))throw new InvalidDataException("重复的字段 "+key+"。");
                    Need(':');
                    read(key);
                } while(Take(','));
                Need('}');
            }
            double Value(string name,double min,double max)
            {
                Space();
                var match=Numeric.Match(text,pos);
                double value;
                if(!match.Success || !Double.TryParse(match.Value,NumberStyles.Float,CultureInfo.InvariantCulture,out value) ||
                   Double.IsNaN(value) || value<min || value>max)
                    throw new InvalidDataException(name+" 的取值范围为 "+min+" 至 "+max+"。");
                pos+=match.Length;
                return value;
            }
            void Clip(Rig rig,string key)
            {
                if(Array.IndexOf(Motions,key)<0)throw new InvalidDataException("未知动作 "+key+"。");
                Need('[');
                if(Take(']'))throw new InvalidDataException("每个动作需提供 1 到 16 帧。未制作的动作可以省略。");
                var frames=new List<double[]>();
                do {
                    if(frames.Count>=MaxFrames)throw new InvalidDataException("每个动作最多 16 帧。");
                    var frame=new double[Bones.Length];
                    Object(name=>{
                        int j=Array.IndexOf(Bones,name);
                        if(j<0)throw new InvalidDataException("未知关节 "+name+"。");
                        frame[j]=Value(name,-Limits[j],Limits[j]);
                    });
                    frames.Add(frame);
                } while(Take(','));
                Need(']');
                rig.Clips.Add(key,frames);
            }
            public Rig Read()
            {
                var rig=new Rig();
                if(text=="")return rig;
                bool version=false;
                Object(key=>{
                    if(key=="version") {
                        version=Take('1');
                        if(!version)throw new InvalidDataException("目前支持 version 为 1 的关节文件。");
                    } else if(key=="clips") {
                        Object(motion=>Clip(rig,motion));
                    } else {
                        int i=Array.IndexOf(Shapes,key);
                        if(i<0)throw new InvalidDataException("未知骨架参数 "+key+"。");
                        rig.Scale[i]=Value(key,.75,1.25);
                    }
                });
                Space();
                if(!version || pos!=text.Length)throw new InvalidDataException("请检查 version 和关节文件格式。");
                return rig;
            }
        }

        internal static void Validate(string json) { new Reader(json).Read(); }

        // Count only authored keys. Procedural and inherited poses are still
        // playable, but should not inflate the template's coverage indicator.
        internal static int[] FrameCounts(string json)
        {
            var rig=new Reader(json??"").Read();
            return Motions.Select(key=>rig.Clips.ContainsKey(key)?rig.Clips[key].Count:0).ToArray();
        }

        internal FrameworkElement Root {get; private set;}
        internal double Phase {get {return (double)frame / Math.Max(1,frames.Items.Count);}}
        readonly Window owner;
        readonly Action<string> change,preview;
        readonly Slider[] sliders=new Slider[Labels.Length];
        readonly TextBlock[] amounts=new TextBlock[Labels.Length];
        readonly ComboBox motions,frames;
        Rig rig;
        string key="idle";
        int frame;
        bool syncing;

        T Get<T>(string name) where T:FrameworkElement {return (T)Root.FindName(name);}
        void Message(string text,bool error=false)
        {
            var status=Get<TextBlock>("Feedback");
            status.Foreground=error?Warning:Leaf;
            status.Text=text;
            status.ToolTip=text;
        }
        void Try(Action action)
        {
            try {action();}
            catch(Exception ex){Message(ex.Message,true);}
        }
        internal RigEditor(Window owner,string current,Action<string> change,Action<string> preview,Action apply)
        {
            this.owner=owner; this.change=change; this.preview=preview;
            rig=new Reader(current??"").Read();
            using(var stream=new MemoryStream(Import.Resource("RigEditor.xaml")))
                Root=(FrameworkElement)XamlReader.Load(stream);
            motions=Get<ComboBox>("Motion");
            frames=Get<ComboBox>("Keyframe");
            for(int i=0;i<Labels.Length;i++)AddSlider(i);
            motions.SelectionChanged+=(s,e)=>{
                if(syncing || motions.SelectedIndex<0)return;
                string name=Motions[motions.SelectedIndex];
                SelectMotion(name);
                preview(name);
            };
            frames.SelectionChanged+=(s,e)=>{
                if(syncing || frames.SelectedIndex<0)return;
                SelectFrame(frames.SelectedIndex);
            };
            Get<Button>("Example").Click+=(s,e)=>Try(()=>Load(Encoding.UTF8.GetString(Import.Resource("InkCatRig.json")).TrimStart('\uFEFF')));
            Get<Button>("ImportRig").Click+=(s,e)=>Try(Open);
            Get<Button>("ExportRig").Click+=(s,e)=>Try(Export);
            Get<Button>("ResetRig").Click+=(s,e)=>Try(()=>Load(""));
            Get<Button>("ApplyRig").Click+=(s,e)=>Try(apply);
            Get<Button>("ClearClip").Click+=(s,e)=>{
                rig.Clips.Remove(key); frame=0; Publish(true);
            };
            Get<Button>("AddFrame").Click+=(s,e)=>AddFrame();
            Get<Button>("RemoveFrame").Click+=(s,e)=>RemoveFrame();
            Refresh();
            Message("调整后即时预览，应用后保存到桌面。");
        }

        void AddSlider(int i)
        {
            bool shape=i<Shapes.Length;
            int j=i-Shapes.Length;
            var row=new DockPanel{Height=26};
            var label=new TextBlock{Text=Labels[i],Width=45,FontSize=13,VerticalAlignment=VerticalAlignment.Center};
            var amount=amounts[i]=new TextBlock{Width=54,TextAlignment=TextAlignment.Right,FontSize=12,Foreground=Leaf,VerticalAlignment=VerticalAlignment.Center};
            DockPanel.SetDock(amount,Dock.Right);
            var slider=sliders[i]=new Slider{
                Minimum=shape?75:-Limits[j], Maximum=shape?125:Limits[j],
                SmallChange=1,LargeChange=5,TickFrequency=1,IsSnapToTickEnabled=true,IsMoveToPointEnabled=true,
                VerticalAlignment=VerticalAlignment.Center
            };
            Root.RegisterName("Rig_"+(shape?Shapes[i]:Bones[j]),slider);
            System.Windows.Automation.AutomationProperties.SetName(slider,Labels[i]);
            slider.ValueChanged+=(s,e)=>{
                if(syncing)return;
                bool newClip=!shape && !rig.Clips.ContainsKey(key);
                if(shape)rig.Scale[i]=slider.Value/100.0;
                else Editable()[frame][j]=slider.Value;
                amount.Text=ValueLabel(i,slider.Value);
                Publish(newClip);
            };
            row.Children.Add(label);row.Children.Add(amount);row.Children.Add(slider);
            Get<StackPanel>(shape?"Shape":"Angles").Children.Add(row);
        }
        static string ValueLabel(int i,double value)
        {
            return value.ToString("0.#",CultureInfo.CurrentCulture)+(i<Shapes.Length?"%":"°");
        }
        List<double[]> Editable()
        {
            var source=rig.Source(key);
            if(source==null)rig.Clips[key]=new List<double[]>{new double[Bones.Length]};
            else if(source!=key)rig.Clips[key]=rig.Clips[source].Select(f=>(double[])f.Clone()).ToList();
            return rig.Clips[key];
        }
        void AddFrame()
        {
            string source=rig.Source(key);
            if(source!=null && rig.Clips[source].Count>=MaxFrames)return;
            var list=Editable();
            if(source!=null) {
                var copy=(double[])list[frame].Clone();
                list.Insert(++frame,copy);
            }
            Publish(true);
        }
        void RemoveFrame()
        {
            List<double[]> list;
            if(!rig.Clips.TryGetValue(key,out list))return;
            list.RemoveAt(frame);
            if(list.Count==0)rig.Clips.Remove(key);
            frame=Math.Max(0,Math.Min(frame,list.Count-1));
            Publish(true);
        }
        void Publish(bool refresh)
        {
            if(refresh)Refresh();
            Try(()=>{
                change(rig.IsDefault?"":rig.Json());
                Message("预览已更新，点击「应用到桌面」保存。");
            });
        }
        internal void SelectMotion(string name)
        {
            if(syncing || name==key || Array.IndexOf(Motions,name)<0)return;
            key=name;frame=0;Refresh();
        }
        void SelectFrame(int index)
        {
            if(index<0 || index==frame)return;
            frame=index;Refresh();
        }
        void Refresh()
        {
            syncing=true;
            try {
                motions.Items.Clear();
                foreach(string name in Motions) {
                    var source=rig.Source(name);
                    string status=source==null?"内置":source!=name?"沿用"+Titles[Array.IndexOf(Motions,source)]:rig.Clips[name].Count+" 帧";
                    string group=Clips.FreeStates.Contains(name)?"自由 · ":Clips.ChaseStates.Contains(name)?"互动 · ":"";
                    motions.Items.Add(group+Titles[Array.IndexOf(Motions,name)]+"  ·  "+status);
                }
                motions.SelectedIndex=Array.IndexOf(Motions,key);
                Get<TextBlock>("Coverage").Text="自制 "+rig.Clips.Count+" / "+Motions.Length;
                string src=rig.Source(key);
                int count=src==null?0:rig.Clips[src].Count;
                frames.Items.Clear();
                if(count==0)frames.Items.Add("内置姿态");
                for(int i=0;i<count;i++)frames.Items.Add("第 "+(i+1)+" / "+count+" 帧");
                frame=Math.Min(frame,Math.Max(0,count-1));
                frames.SelectedIndex=frame;
                frames.IsEnabled=count>1;
                Get<Button>("AddFrame").IsEnabled=count<MaxFrames;
                Get<Button>("RemoveFrame").IsEnabled=src==key;
                Get<Button>("ClearClip").IsEnabled=src==key;
                var timeline=Get<System.Windows.Controls.Primitives.UniformGrid>("Timeline");
                timeline.Children.Clear();
                timeline.Columns=Math.Max(1,count);
                for(int i=0;i<count;i++) {
                    int index=i;
                    var dot=new Button{Padding=new Thickness(0),Margin=new Thickness(1,5,1,5),BorderThickness=new Thickness(0),
                        Background=i==frame?Leaf:Pale,ToolTip="第 "+(i+1)+" 帧"};
                    System.Windows.Automation.AutomationProperties.SetName(dot,(string)dot.ToolTip);
                    dot.Click+=(s,e)=>SelectFrame(index);
                    timeline.Children.Add(dot);
                }
                var angles=count>0?rig.Clips[src][frame]:new double[Bones.Length];
                for(int i=0;i<sliders.Length;i++) {
                    // Programmatic Slider.Value assignments do not snap to
                    // ticks. Keep 1.15 × 100 on its exact 115% tick without
                    // rounding the user's saved proportions or joint data.
                    double val=i<Shapes.Length?Math.Round(rig.Scale[i]*100,10):angles[i-Shapes.Length];
                    sliders[i].Value=val;
                    amounts[i].Text=ValueLabel(i,val);
                }
                int free=Array.IndexOf(Clips.FreeStates,key);
                Get<TextBlock>("Hint").Text=free>=0?FreeHints[free]:src==null?
                    "拖动关节滑杆可添加第一帧。其他动作仍会自动播放。":src!=key?
                    "此动作沿用已有关键帧。调整滑杆会创建独立副本，原动作保持不变。":count==1?
                    "单帧会保持当前偏移。点「加帧」复制这一帧，再拖动滑杆制作变化。":
                    "关键帧等间隔平滑衔接。走跑跟随步态，其余动作按自身周期播放。";
            } finally {syncing=false;}
        }

        internal void Load(string json)
        {
            var next=new Reader(json).Read();
            rig=next; frame=0;
            key=Motions.FirstOrDefault(k=>rig.Clips.ContainsKey(k))??"idle";
            Publish(true);
            preview(key);
        }
        void Open()
        {
            var dialog=new OpenFileDialog{Title="导入墨团关节动画",Filter="关节动画 (*.rig.json)|*.rig.json|JSON (*.json)|*.json"};
            if(dialog.ShowDialog(owner)!=true)return;
            if(new FileInfo(dialog.FileName).Length>MaxBytes)throw new InvalidDataException("关节文件不能超过 32 KiB。");
            string json=Packs.ReadText(dialog.FileName,MaxBytes);
            if(String.IsNullOrWhiteSpace(json))throw new InvalidDataException("关节文件为空。");
            Load(json);
        }
        void Export()
        {
            var dialog=new SaveFileDialog{Title="导出墨团关节动画",FileName="墨团.rig.json",DefaultExt=".rig.json",Filter="关节动画 (*.rig.json)|*.rig.json"};
            if(dialog.ShowDialog(owner)!=true)return;
            string target=Path.GetFullPath(dialog.FileName);
            string temp=Path.Combine(Path.GetDirectoryName(target),Guid.NewGuid().ToString("N")+".tmp");
            try {
                File.WriteAllText(temp,rig.Json(),new UTF8Encoding(false));
                if(File.Exists(target))File.Replace(temp,target,null);else File.Move(temp,target);
            } finally {if(File.Exists(temp))File.Delete(temp);}
            Message("已导出 "+Path.GetFileName(target));
        }
    }
}
