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
        static readonly string[] Defaults={"click","none","jump","park","sleep","none","park","roll","dizzy"};
        static readonly string[] Codes={"none","park","next","jump","idle","walk","run","click","drag","roll","dizzy","sleep"};
        static readonly string[] Titles={"无指令","固定休息 / 解除固定","切换道具","跳跃","待机 · idle","移动 · walk","冲刺 · run","点击 · click","拖动 · drag","翻滚 · roll","摇晃 · dizzy","睡眠 · sleep"};
        static string Config {get{return Path.Combine(Packs.Root,"play.json");}}
        static string Folder {get{return Path.Combine(Packs.Root,"Pointers");}}
        internal readonly UserControl View;
        internal Action<int> Committed;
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
                var row=new DockPanel{Height=38};
                var input=new ComboBox{Width=211,Height=31,ItemsSource=Titles,VerticalAlignment=VerticalAlignment.Center};
                int index=values.TryGetValue(Keys[i],out saved)?Array.IndexOf(Codes,saved as string):-1;
                input.SelectedIndex=index>=0?index:Array.IndexOf(Codes,Defaults[i]);
                System.Windows.Automation.AutomationProperties.SetName(input,Events[i]);
                DockPanel.SetDock(input,Dock.Right);
                row.Children.Add(input);
                var label=new TextBlock{Text=Events[i],VerticalAlignment=VerticalAlignment.Center};
                if(Keys[i]=="Middle"){
                    Action update=()=>{
                        label.Text=input.SelectedIndex==1?"中键双击":"中键按下";
                        System.Windows.Automation.AutomationProperties.SetName(input,label.Text);
                    };
                    input.SelectionChanged+=(s,e)=>update();
                    update();
                }
                row.Children.Add(label);
                Get<StackPanel>("Mappings").Children.Add(row);
                Mappings[i]=input;
            }
            Get<Button>("Defaults").Click+=(s,e)=>{for(int i=0;i<Keys.Length;i++)Mappings[i].SelectedIndex=Array.IndexOf(Codes,Defaults[i]);};
            Get<Button>("AddPointer").Click+=(s,e)=>Try(()=>{
                var dialog=new OpenFileDialog{Title="添加鼠标道具",Filter="透明 PNG|*.png"};
                if(dialog.ShowDialog(Window.GetWindow(View))==true)ImportPointer(dialog.FileName);
            });
            Get<Button>("Enable").Click+=(s,e)=>Commit(6);
            Get<Button>("KeepMode").Click+=(s,e)=>Commit(10);
            Get<Button>("Save").Click+=(s,e)=>Commit(9);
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
            for(int i=0;i<Keys.Length;i++)config.Add(Keys[i],Codes[Mappings[i].SelectedIndex]);
            Packs.WriteJson(Config,config);
        }
        void Commit(int code){
            Try(()=>{
                Save();
                if(Committed!=null)Committed(code);
                Get<TextBlock>("Feedback").Text=code==6?"已保存，互动已开启。":code==9?"已保存，当前为普通跟随。":"已保存，当前模式保持不变。";
            });
        }
    }
}
