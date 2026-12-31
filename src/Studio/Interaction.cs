using System;
using System.IO;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Web.Script.Serialization;
using Microsoft.Win32;

namespace MouseFeat
{
    internal sealed class Interaction
    {
        static readonly string[] Keys={"Press","Single","Double","Triple","Hold","Right","Middle","WheelUp","WheelDown"};
        static readonly string[] Events={"左键按下","左键单击","左键双击","左键三连击","左键长按  500 ms","右键按下","中键按下","滚轮向上","滚轮向下"};
        static readonly string[] Defaults={"none","click","jump","park","sleep","none","park","roll","roll"};
        static readonly string[] Codes={"none","park","next","jump","idle","walk","run","click","drag","roll","dizzy","sleep"};
        static readonly string[] Titles={"无指令","固定休息 / 解除固定","切换道具","跳跃","待机","移动","冲刺","点击 / 猫探爪","拖动","翻滚 / 猫追尾","摇晃","睡眠"};
        static string Config {get{return Path.Combine(Packs.Root,"play.json");}}
        static string Folder {get{return Path.Combine(Packs.Root,"Pointers");}}
        internal readonly UserControl View;
        internal Action<int> Committed;
        internal bool HasChanges { get; private set; }
        int[] initial;
        internal int SavedMapping(int eventIndex){return initial[eventIndex];}
        // Use only committed choices. Switching between settings pages or
        // previewing a draft never flips the live pointer.
        internal string SavedPointer {get{return props[initial[Keys.Length]];}}
        internal bool HideProps {get{return SavedPointer=="none";}}
        internal readonly ComboBox[] Mappings=new ComboBox[Keys.Length];
        readonly List<string> props=new List<string>{"wand","laser","bait","none"};
        readonly ComboBox pointer;
        internal T Get<T>(string id) where T:FrameworkElement {return (T)View.FindName(id);}
        static IDictionary<string,object> Read()
        {
            try {
                if(File.Exists(Config)){
                    byte[] raw=Packs.ReadBytes(Config,8192);
                    var parsed=new JavaScriptSerializer{MaxJsonLength=8192,RecursionLimit=3}.DeserializeObject(System.Text.Encoding.UTF8.GetString(raw)) as IDictionary<string,object>;
                    if(parsed!=null)return parsed;
                }
            } catch(IOException){} catch(InvalidDataException){} catch(ArgumentException){} catch(InvalidOperationException){} catch(UnauthorizedAccessException){}
            return new Dictionary<string,object>();
        }
        internal Interaction()
        {
            using(var stream=new MemoryStream(Import.Resource("Interaction.xaml")))View=(UserControl)XamlReader.Load(stream);
            var values=Read();
            // Migrate only the former default pair. Versioned choices are explicit.
            object up,down,version;
            bool legacy=!values.TryGetValue("WheelVersion",out version) || (version is int && (int)version<2);
            object press,single;
            if(legacy && values.TryGetValue("Press",out press) && "click".Equals(press) &&
               values.TryGetValue("Single",out single) && "none".Equals(single)){
                values["Press"]="none";
                values["Single"]="click";
            }
            if(legacy && (!values.TryGetValue("WheelUp",out up) || "roll".Equals(up)) &&
               values.TryGetValue("WheelDown",out down) && "dizzy".Equals(down))
                values["WheelDown"]="roll";
            object saved;
            pointer=Get<ComboBox>("Pointer");
            foreach(string title in new[]{"逗猫棒 · 羽毛","激光点","鱼饵 · 涟漪","仅系统指针"})pointer.Items.Add(title);
            if(Directory.Exists(Folder))foreach(var file in Directory.EnumerateFiles(Folder,"prop-*.png").OrderBy(p=>p)){
                string name=Path.GetFileNameWithoutExtension(file).Substring(5);
                if(name.Length>0 && name.Length<=32)AddProp(name);
            }
            pointer.SelectedIndex=values.TryGetValue("Pointer",out saved)?Math.Max(0,props.IndexOf(saved as string)):0;
            Get<CheckBox>("Reading").IsChecked=!values.TryGetValue("Reading",out saved) || !false.Equals(saved);
            Get<CheckBox>("Hotkeys").IsChecked=!values.TryGetValue("Hotkeys",out saved) || !false.Equals(saved);
            for(int i=0;i<Keys.Length;i++){
                var row=new DockPanel{Height=46};
                var input=new ComboBox{Width=211,ItemsSource=Titles,VerticalAlignment=VerticalAlignment.Center};
                int index=values.TryGetValue(Keys[i],out saved)?Array.IndexOf(Codes,saved as string):-1;
                input.SelectedIndex=index>=0?index:Array.IndexOf(Codes,Defaults[i]);
                if(Keys[i]=="WheelUp" || Keys[i]=="WheelDown")
                    input.ToolTip="猫追尾时，上滚向左转，下滚向右转。";
                System.Windows.Automation.AutomationProperties.SetName(input,Events[i]);
                System.Windows.Automation.AutomationProperties.SetAutomationId(input,"Binding"+Keys[i]);
                DockPanel.SetDock(input,Dock.Right);
                row.Children.Add(input);
                var label=new TextBlock{Text=Events[i],FontSize=14,VerticalAlignment=VerticalAlignment.Center};
                if(Keys[i]=="Middle"){
                    Action update=()=>{
                        label.Text=input.SelectedIndex==1?"中键双击":"中键按下";
                        System.Windows.Automation.AutomationProperties.SetName(input,label.Text);
                        Get<TextBlock>("PinHint").Text=input.SelectedIndex==1?
                            "双击中键固定桌宠，再双击解除。固定期间只播放自由动作，忽略其他鼠标指令。":
                            "固定桌宠后，用同一种操作解除固定。固定期间只播放自由动作，忽略其他鼠标指令。";
                    };
                    input.SelectionChanged+=(s,e)=>update();
                    update();
                }
                row.Children.Add(label);
                Get<StackPanel>(i<5?"Mappings":"OtherMappings").Children.Add(row);
                Mappings[i]=input;
                input.SelectionChanged+=(s,e)=>MarkChanged();
            }
            // All pages stay mounted. Navigating between them must never
            // discard a pending edit, re-read play.json or change live mode.
            foreach(string id in new[]{"MouseNav","PointerNav","KeysNav"})
                Get<RadioButton>(id).Checked+=(s,e)=>Get<ScrollViewer>("PreferencesScroll").ScrollToTop();
            pointer.SelectionChanged+=(s,e)=>MarkChanged();
            foreach(string id in new[]{"Hotkeys","Reading"}){
                var box=Get<CheckBox>(id);
                box.Checked+=(s,e)=>MarkChanged();
                box.Unchecked+=(s,e)=>MarkChanged();
            }
            AddShortcuts();
            initial=Selections();
            Get<Button>("Defaults").Click+=(s,e)=>{for(int i=0;i<Keys.Length;i++)Mappings[i].SelectedIndex=Array.IndexOf(Codes,Defaults[i]);};
            Get<Button>("AddPointer").Click+=(s,e)=>Try(()=>{
                var dialog=new OpenFileDialog{Title="添加鼠标道具",Filter="透明 PNG|*.png"};
                if(dialog.ShowDialog(Window.GetWindow(View))==true)ImportPointer(dialog.FileName);
            });
            Get<Button>("Enable").Click+=(s,e)=>Commit(6);
            Get<Button>("KeepMode").Click+=(s,e)=>Commit(10);
            Get<Button>("Save").Click+=(s,e)=>Commit(9);
        }
        internal void ShowReading()
        {
            Get<RadioButton>("PointerNav").IsChecked=true;
            Get<CheckBox>("Reading").BringIntoView();
        }
        internal void ShowPointer()
        {
            Get<RadioButton>("PointerNav").IsChecked=true;
            Get<ScrollViewer>("PreferencesScroll").ScrollToTop();
            pointer.Focus();
        }
        // Compare with the last save so toggling a control back to its
        // original value also clears the pending-changes indicator.
        int[] Selections()
        {
            return Mappings.Select(m=>m.SelectedIndex).Concat(new[]{
                pointer.SelectedIndex,
                Get<CheckBox>("Reading").IsChecked==true?1:0,
                Get<CheckBox>("Hotkeys").IsChecked==true?1:0
            }).ToArray();
        }
        void MarkChanged()
        {
            HasChanges=!initial.SequenceEqual(Selections());
            Get<TextBlock>("Feedback").Text=HasChanges?"有未保存的全局设置。":"仅保存设置时，互动状态不变。";
        }
        void AddShortcuts()
        {
            // Keep these descriptions aligned with KEYS in native/src/desktop.rs.
            var pet=Get<StackPanel>("PetKeys");
            Shortcut(pet,"互动开关","M");
            Shortcut(pet,"暂停或恢复跟随","P");
            Shortcut(pet,"固定或解除固定","K");
            Shortcut(pet,"自在玩或召回","F");
            Shortcut(pet,"切换道具","T");
            var scenes=Get<StackPanel>("SceneKeys");
            Shortcut(scenes,"激光追逐","1");
            Shortcut(scenes,"鱼群追饵","2");
            Shortcut(scenes,"退出互动","0");
            Shortcut(scenes,"阅读避让开关","R");
            Shortcut(scenes,"打开工坊","O");
        }
        void Shortcut(StackPanel parent,string title,string key)
        {
            var row=new DockPanel{Height=46};
            var chord=new StackPanel{Orientation=Orientation.Horizontal,VerticalAlignment=VerticalAlignment.Center};
            DockPanel.SetDock(chord,Dock.Right);
            foreach(var letter in new[]{"Ctrl","Alt",key}){
                var cap=new Border{Style=(Style)View.FindResource("SettingsKeycap")};
                cap.Child=new TextBlock{Text=letter,FontFamily=new System.Windows.Media.FontFamily("Segoe UI"),
                    FontWeight=FontWeights.SemiBold,FontSize=13,TextAlignment=TextAlignment.Center};
                chord.Children.Add(cap);
            }
            row.Children.Add(chord);
            row.Children.Add(new TextBlock{Text=title,FontSize=14,VerticalAlignment=VerticalAlignment.Center});
            parent.Children.Add(row);
        }
        void Try(Action action){
            try{action();}
            catch(Exception ex){MessageBox.Show(Window.GetWindow(View),ex.Message,"MouseFeat",MessageBoxButton.OK,MessageBoxImage.Warning);}
        }
        void AddProp(string name){
            props.Add("png:"+name);
            pointer.Items.Add("自定义 · "+name);
        }
        internal void ImportPointer(string file){
            byte[] clean=Convert.FromBase64String(Sticker.Import(Packs.ReadBytes(file,Sticker.MaxBytes)));
            string stem=Path.GetFileNameWithoutExtension(file).Trim().TrimEnd('.');
            if(stem.Length==0 || stem.Length>25)stem="新道具";
            Directory.CreateDirectory(Folder);
            string name=stem;
            for(int n=2;File.Exists(Path.Combine(Folder,"prop-"+name+".png"));n++)name=stem+" "+n;
            using(var stream=new FileStream(Path.Combine(Folder,"prop-"+name+".png"),FileMode.CreateNew,FileAccess.Write,FileShare.None))stream.Write(clean,0,clean.Length);
            AddProp(name);pointer.SelectedIndex=props.Count-1;
        }
        internal void Save(){
            var config=new Dictionary<string,object>{{"Pointer",props[pointer.SelectedIndex]},{"Hotkeys",Get<CheckBox>("Hotkeys").IsChecked==true},{"Reading",Get<CheckBox>("Reading").IsChecked==true}};
            config.Add("WheelVersion",2);
            for(int i=0;i<Keys.Length;i++)config.Add(Keys[i],Codes[Mappings[i].SelectedIndex]);
            Packs.WriteJson(Config,config);
            initial=Selections();
            HasChanges=false;
        }
        void Commit(int code){
            Try(()=>{
                Save();
                if(Committed!=null)Committed(code);
                Get<TextBlock>("Feedback").Text=code==6?"已保存，下次启动也会开启互动。":code==9?"已保存，下次启动仍为普通跟随。":
                    HideProps?"已保存，所有场景仅显示系统指针。":"已保存，当前模式保持不变。";
            });
        }
    }
}
