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
            Snapshot(studio.Window,name,896,634);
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
        public static void Run(bool render)
        {
            string env=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string tmp=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"mousefeat-studio-"+Guid.NewGuid().ToString("N"))).FullName;
            Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",tmp);
            try
            {
                var pets=Program.Originals();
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
                Checks.Require(interactive.Mappings.Length==9 && interactive.Get<CheckBox>("Reading").IsChecked==false,"interaction defaults");
                if(render) Snapshot(interactive.Window,"interaction",820,646);
                interactive.Get<CheckBox>("Reading").IsChecked=true;
                interactive.Mappings[2].SelectedIndex=6;
                interactive.ImportPointer(Path.Combine(idle,"0001.png"));
                interactive.ImportPointer(Path.Combine(idle,"0001.png"));
                interactive.Save();
                interactive.Window.Close();
                var restored=new Interaction();
                Checks.Require(restored.Mappings[2].SelectedIndex==6 && restored.Get<CheckBox>("Reading").IsChecked==true &&
                    restored.Get<ComboBox>("Pointer").SelectedItem.ToString()=="自定义 · 0001 2" && Directory.GetFiles(Path.Combine(tmp,"Pointers")).Length==2,"custom pointer and command round trip");
                restored.Window.Close();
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
                    var cards=studio.Get<StackPanel>("Cards");
                    var actions=studio.Get<System.Windows.Controls.Primitives.UniformGrid>("Actions");
                    Checks.Require(cards.Children.Count==4 && actions.Children.Count==8,"control counts");
                    if(render){studio.TestFrame(); Capture(studio,"studio");}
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
                    Checks.Require(active=="墨团" && Packs.Custom().Length==2,"switch back");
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
