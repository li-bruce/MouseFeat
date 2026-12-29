using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace MouseFeat
{
    internal static class StudioChecks
    {
        static void Click(Button button)
        {
            button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        }
        static void Capture(Studio studio,string name)
        {
            Snapshot(studio.Window,name,896,690);
        }
        static void Snapshot(Window window,string name,int w,int h)
        {
            var view=(Viewbox)window.Content;
            var panel=(Grid)view.Child;
            window.Dispatcher.Invoke(DispatcherPriority.Render,new Action(()=>{}));
            panel.Measure(new Size(w,h));
            panel.Arrange(new Rect(0,0,w,h));
            panel.UpdateLayout();
            var capture=new RenderTargetBitmap((int)Math.Ceiling(w*1.25),(int)Math.Ceiling(h*1.25),120,120,PixelFormats.Pbgra32);
            capture.Render(panel);
            var png=new PngBitmapEncoder();
            png.Frames.Add(BitmapFrame.Create(capture));
            using(var stream=File.Create("build/"+name+".png")) png.Save(stream);
        }
        static void PreviewTrace(Pet cat)
        {
            var canvas=new WriteableBitmap(964,586,192,192,PixelFormats.Pbgra32,null);
            var data=new int[canvas.PixelWidth*canvas.PixelHeight];
            var stamps=new System.Collections.Generic.HashSet<int>();
            for(int mode=0;mode<=2;mode++)using(var view=new NativePreview(cat,mode)){
                int hash=0;
                for(int i=0;i<90;i++){
                    var f=new NativePreview.Frame{Size=100,Distance=12,Response=25,Sleep=12,Outline=1,
                        Time=i/60.0,Delta=1.0/60,Live=i>=25 && i<65?1:0,
                        X=900-i*10,Y=310,Action=2,Clicks=i==33?1:0,Wheel=i==47?1:0,
                        Gestures=1,Prop=mode};
                    view.Draw(canvas,f);
                    if(i%5!=0)continue;
                    canvas.CopyPixels(data,canvas.PixelWidth*4,0);
                    int visible=0;
                    for(int j=0;j<data.Length;j+=13)if(data[j]!=0) {
                        hash=unchecked(hash*31+data[j]);
                        visible++;
                    }
                    Checks.Require(visible>80,"empty procedural preview");
                }
                Checks.Require(stamps.Add(hash),"duplicate procedural scene");
            }
            Console.WriteLine("PASS 270 shared renderer frames, hover, return, gestures and distinct visible output");
        }
        public static void Run(bool render)
        {
            string env=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string tmp=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"mousefeat-studio-"+Guid.NewGuid().ToString("N"))).FullName;
            Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",tmp);
            try
            {
                var pets=Program.Originals();
                PreviewTrace(pets[0]);
                Checks.Require(pets.Length==4 && pets[3].Name=="蓝羽","built-ins");
                var folder=Import.Load(Path.GetFullPath("examples/蓝羽"));
                folder.Name="测试鸟";
                Checks.Require(Clips.Check(Import.RenamedZip(folder))=="测试鸟","renamed pack");
                string kit=Import.ExportKit(tmp);
                Checks.Require(File.Exists(Path.Combine(kit,"templates/creator.html")),"offline creator missing");
                Checks.Require(File.Exists(Path.Combine(kit,"templates/128px/pet.json")) && File.Exists(Path.Combine(kit,"docs/ANIMATION.md")),"kit missing");
                var project=Directory.CreateDirectory(Path.Combine(tmp,"new animation")).FullName;
                File.Copy(Path.Combine(kit,"templates/128px/pet.json"),Path.Combine(project,"pet.json"));
                var idle=Directory.CreateDirectory(Path.Combine(project,"idle")).FullName;
                using(var one=new System.Drawing.Bitmap(128,128))
                {
                    one.SetPixel(64,64,System.Drawing.Color.Red);
                    one.Save(Path.Combine(idle,"0002.png"),System.Drawing.Imaging.ImageFormat.Png);
                    one.SetPixel(64,64,System.Drawing.Color.Blue);
                    one.Save(Path.Combine(idle,"0001.png"),System.Drawing.Imaging.ImageFormat.Png);
                }
                File.Copy("examples/蓝羽/walk.png",Path.Combine(project,"walk.png"));
                var interactive=new Interaction();
                Checks.Require(interactive.Mappings.Length==9 && interactive.Get<CheckBox>("Reading").IsChecked==true,"interaction defaults");
                interactive.Get<CheckBox>("Reading").IsChecked=false;
                interactive.Mappings[2].SelectedIndex=6;
                interactive.ImportPointer(Path.Combine(idle,"0001.png"));
                interactive.ImportPointer(Path.Combine(idle,"0001.png"));
                interactive.Save();
                var restored=new Interaction();
                Checks.Require(restored.Mappings[2].SelectedIndex==6 && restored.Get<CheckBox>("Reading").IsChecked==false &&
                    restored.Get<ComboBox>("Pointer").SelectedItem.ToString()=="自定义 · 0001 2" && Directory.GetFiles(Path.Combine(tmp,"Pointers")).Length==2,"custom pointer and command round trip");
                restored.Mappings[2].SelectedIndex=3;
                restored.Get<ComboBox>("Pointer").SelectedIndex=0;
                restored.Get<CheckBox>("Reading").IsChecked=true;
                restored.Save();
                Console.WriteLine("PASS interaction settings, 9 bindings and imported pointer persistence");
                var custom=Import.Load(Path.Combine(project,"pet.json"));
                using(var clips=new Clips(Convert.FromBase64String(custom.Animation)))
                {
                    Checks.Require(clips.Frames(0)==2 && clips.Frames(1)==12 && clips.Frames(2)==12 && clips.Frames(3)==2,"sequence, strip, fallback");
                }
                File.Copy("examples/蓝羽/idle.png",Path.Combine(project,"idle.png"));
                bool rejected=false;
                try { Import.Load(project); } catch(InvalidDataException) { rejected=true; }
                Checks.Require(rejected,"conflicting frame sources");
                string active=null;
                using(var studio=new Studio(pets,new Pet[0],new Options(),(p,o)=>active=p.Name,()=>{}))
                {
                    var cards=studio.Get<WrapPanel>("Cards");
                    var actions=studio.Get<System.Windows.Controls.Primitives.UniformGrid>("Actions");
                    Checks.Require(cards.Children.Count==6 && actions.Children.Count==8,"control counts");
                    if(render){studio.TestFrame(); Capture(studio,"studio");}
                    int notice=0;
                    studio.Notify=n=>notice=n;
                    Click(studio.Get<Button>("Interactions"));
                    Checks.Require(studio.InSettings && studio.Get<ContentControl>("SettingsHost").Content==studio.Settings.View &&
                        studio.Get<StackPanel>("Library").Visibility==Visibility.Collapsed,"single window interaction page");
                    studio.Settings.Get<CheckBox>("Reading").IsChecked=true;
                    if(render)Capture(studio,"interaction");
                    Click(studio.Settings.Get<Button>("KeepMode"));
                    Checks.Require(notice==10 && new Interaction().Get<CheckBox>("Reading").IsChecked==true,"save while keeping mode");
                    Click(studio.Get<Button>("PetsTab"));
                    Checks.Require(!studio.InSettings,"return to library");
                    foreach(int index in new[]{4,5}) {
                        string scene=index==4?"laser":"fish";
                        Click((Button)cards.Children[index]);
                        Checks.Require(studio.Get<TextBlock>("PetName").Text==(index==4?"黑猫追激光":"鱼群追饵") &&
                            actions.Visibility==Visibility.Collapsed,"chase card preview");
                        for(int n=0;n<8;n++)studio.TestFrame();
                        if(render) Capture(studio,"studio-"+scene);
                        Click(studio.Get<Button>("Replay"));
                        studio.Apply();
                        Checks.Require(Packs.LoadOptions().Scene==scene && Packs.LoadOptions().Selected=="墨团","persist scene");
                        using(var reopened=new Studio(pets,new Pet[0],Packs.LoadOptions(),(p,o)=>{},()=>{})) {
                            reopened.TestFrame();
                            Checks.Require(reopened.Get<TextBlock>("PetName").Text==studio.Get<TextBlock>("PetName").Text,"restore scene");
                        }
                    }
                    Click((Button)cards.Children[4]);
                    Click(studio.Get<Button>("SkinTab"));
                    studio.Get<ComboBox>("ScenePointer").SelectedIndex=2;
                    studio.Get<TextBox>("SceneName").Text="墨团追羽毛";
                    studio.TestFrame();
                    if(render)Capture(studio,"scene-editor");
                    Click(studio.Get<Button>("SaveScene"));
                    Checks.Require(cards.Children.Count==1 && LocalScenes.All().Single().ScenePointer=="wand","saved chase card");
                    studio.Apply();
                    var saved=Packs.LoadOptions();
                    Checks.Require(saved.Scene=="laser" && saved.SceneName=="墨团追羽毛" && saved.ScenePointer=="wand","apply custom chase");
                    using(var reopened=new Studio(pets,new Pet[0],saved,(p,o)=>{},()=>{})) {
                        reopened.TestFrame();
                        Checks.Require(reopened.Get<WrapPanel>("Cards").Children.Count==7 &&
                            reopened.Get<TextBlock>("PetName").Text=="墨团追羽毛","restore local cards");
                    }
                    Click(studio.Get<Button>("All"));
                    Click((Button)cards.Children[0]);studio.Apply();
                    Click((Button)cards.Children[6]);studio.RemovePersonal();
                    Checks.Require(cards.Children.Count==6 && LocalScenes.All().Length==0,"scene removal");
                    for(int i=0;i<8;i++){Click((Button)actions.Children[i]);studio.TestFrame();}
                    Click((Button)actions.Children[0]);
                    var economy=studio.Get<CheckBox>("Economy");
                    Checks.Require(economy.IsChecked==true,"economy default");
                    economy.IsChecked=false;
                    economy.RaiseEvent(new RoutedEventArgs(CheckBox.ClickEvent));
                    Click(studio.Get<Button>("SkinTab"));
                    ((ComboBox)((DockPanel)studio.Get<StackPanel>("Parts").Children[0]).Children[1]).SelectedIndex=1;
                    if(render){studio.TestFrame(); Capture(studio,"editor");}
                    studio.Apply();
                    Checks.Require(!Packs.LoadOptions().Economy,"economy saved");
                    Checks.Require(active=="墨团 2" && Packs.Custom()[0].Ears=="round","save edited pet");
                    studio.Open(Path.Combine(kit,"蓝羽.zip"));
                    for(int i=0;i<8;i++)
                    {
                        Click((Button)actions.Children[i]);
                        studio.TestFrame();
                        var transport=(StackPanel)studio.Get<StackPanel>("Details").Children[8];
                        Click((Button)transport.Children[2]);
                        studio.TestFrame();
                        Checks.Require(((Button)transport.Children[1]).Content.ToString()=="继续","step frame");
                        if(i==4 && render) Capture(studio,"bird");
                        Click((Button)transport.Children[0]); Click((Button)transport.Children[1]);
                    }
                    studio.Apply();
                    Checks.Require(active=="蓝羽 2" && Packs.LoadOptions().Selected==active,"import new bird");
                    Click((Button)cards.Children[0]);
                    studio.Apply();
                    Checks.Require(active=="墨团" && Packs.Custom().Length==2 && Packs.LoadOptions().Scene=="","switch back");
                    Click(studio.Get<Button>("Mine"));
                    Checks.Require(cards.Children.Count==2,"local filter");
                    Click((Button)cards.Children[0]); studio.RemovePersonal();
                    Checks.Require(Packs.Custom().Length==1 && cards.Children.Count==7,"remove local, keep six built-ins");
                    studio.Open(Path.GetFullPath("examples/cat-walk.zip"));
                    for(int i=0;i<8;i++){Click((Button)actions.Children[i]);studio.TestFrame();}
                    Click(studio.Get<Button>("Keep"));
                    Checks.Require(Packs.Custom().Length==2 && cards.Children.Count==2 &&
                        active=="墨团" && Packs.LoadOptions().Selected=="墨团","save locally without applying");
                    studio.Apply();
                    Checks.Require(active==Packs.LoadOptions().Selected && active!="墨团","apply saved cat");
                    Console.WriteLine("PASS shared Rust preview, six cards, both persistent chase scenes, local filter and removal");
                }
                Console.WriteLine("PASS WPF controls, all 8 actions, kit, import, clone, apply and persist");
            }
            finally
            {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",env);
                Directory.Delete(tmp,true);
            }
        }
    }
}
