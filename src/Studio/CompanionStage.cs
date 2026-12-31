using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    // This sandbox takes only local input. No desktop hooks, settings writes,
    // or learning run here. NativePreview owns the rig, shading and transitions.
    internal sealed class CompanionStage : IDisposable
    {
        enum Scene { Rest, Clip, Sequence, Pointer, Folder }
        readonly Window page;
        readonly Image cat;
        readonly Canvas surface,folder,regions;
        readonly TextBlock now,feedback,hint,scene;
        readonly Button stop,replay;
        readonly ScaleTransform progress;
        readonly NativePreview view;
        readonly WriteableBitmap bitmap;
        readonly Stopwatch clock=new Stopwatch();
        readonly Func<string,string> title;
        readonly Action<string> trigger;
        readonly Options options;
        readonly string global;
        readonly byte[] sample=new byte[4];
        readonly Image custom=new Image{Width=50,Height=50,Stretch=Stretch.Uniform,IsHitTestVisible=false};
        bool training,subscribed,failed,disposed;
        double start,last,scheduled,budget,duration,stepStart;
        int action,pointerCode,index;
        BehaviorStep[] sequence;
        string name,mode,region;
        Action repeat;
        Scene sceneType;
        Point press;
        double reach;

        internal CompanionStage(Window owner,Pet pet,Options opt,Func<string,string> actionName,Action<string> onGesture,string globalPointer)
        {
            page=owner;options=opt;title=actionName;trigger=onGesture;global=globalPointer;
            cat=(Image)page.FindName("Cat");
            surface=(Canvas)page.FindName("StageSurface");
            folder=(Canvas)page.FindName("Folder");
            regions=(Canvas)page.FindName("Regions");
            now=(TextBlock)page.FindName("NowPlaying");
            feedback=(TextBlock)page.FindName("Feedback");
            hint=(TextBlock)page.FindName("StageHint");
            scene=(TextBlock)page.FindName("SceneName");
            replay=(Button)page.FindName("Replay");
            stop=(Button)page.FindName("Stop");
            progress=(ScaleTransform)((Border)page.FindName("Progress")).RenderTransform;
            bitmap=new WriteableBitmap((int)surface.Width,(int)surface.Height,96,96,PixelFormats.Pbgra32,null);
            cat.Source=bitmap;
            surface.Children.Add(custom);
            view=new NativePreview(pet,0);
            try {view.Rig(opt.CatRig);} catch {view.Dispose();throw;}
            surface.MouseLeftButtonDown+=Down;
            surface.MouseMove+=Move;
            surface.MouseLeftButtonUp+=Up;
            surface.LostMouseCapture+=(s,e)=>region=null;
            replay.Click+=(s,e)=>{if(repeat!=null)repeat();};
            stop.Click+=(s,e)=>{Rest();Explain("已停止。可点「重播」再看一次。");};
            page.Loaded+=Sync;
            page.Activated+=Sync;
            page.Deactivated+=Sync;
            page.StateChanged+=Sync;
            page.Closed+=(s,e)=>Dispose();
        }

        internal string Mode {
            set {mode=value;Guide();}
        }
        void Sync(object sender,EventArgs e)
        {
            bool active=!disposed && !failed && page.IsLoaded && page.IsActive && page.WindowState!=WindowState.Minimized;
            if(active==subscribed)return;
            subscribed=active;
            if(active){
                clock.Start();CompositionTarget.Rendering+=Tick;
            } else {
                CancelPress();clock.Stop();CompositionTarget.Rendering-=Tick;
            }
        }
        public void Dispose()
        {
            if(disposed)return;
            disposed=true;
            Sync(null,null);
            CancelPress();
            view.Dispose();
            cat.Source=null;
            custom.Source=null;
        }

        void Guide()
        {
            bool touch=training && sceneType==Scene.Rest && mode!="companion";
            regions.Visibility=touch?Visibility.Visible:Visibility.Collapsed;
            surface.Cursor=touch?Cursors.Hand:Cursors.Arrow;
            if(sceneType==Scene.Rest)
                hint.Text=touch?"轻点头背，或按住滑动后松开":training?"切换到互动或训练，即可摸猫":"选择右侧片段或行为开始试演";
        }
        void Rest()
        {
            CancelPress();
            sceneType=Scene.Rest;
            action=0;sequence=null;
            start=clock.Elapsed.TotalSeconds;
            duration=0;
            now.Text="待机";
            scene.Text=training?"手势试演":"预览";
            folder.Visibility=Visibility.Collapsed;
            custom.Visibility=Visibility.Collapsed;
            stop.IsEnabled=false;
            replay.IsEnabled=repeat!=null;
            progress.ScaleX=0;
            Guide();
        }
        internal void Reset(bool gestures)
        {
            training=gestures;
            repeat=null;
            Rest();
            Explain(gestures?"轻点和抚摸会选取不同的行为。试演结果会显示在这里。":
                "可单独试播每一步，也可指定分支或按概率播放。");
        }
        internal void Explain(string message)
        {
            feedback.Text=message;
            feedback.ToolTip=message;
        }
        // Populate the surface before WPF presents a newly selected shelf.
        internal void FirstFrame(){Draw(clock.Elapsed.TotalSeconds);}
        void Begin(Scene kind,string heading,string message,double seconds,Action again)
        {
            repeat=again;
            Rest();
            sceneType=kind;
            scene.Text=heading;
            stop.IsEnabled=true;
            duration=seconds;
            hint.Text="";
            Guide();
            Explain(message);
        }
        static readonly int[] Lengths={4200,3000,3000,1100,2400,1500,2100,3900,
            8000,3800,3800,2400,2000,2400,1600,2250,3200,2800,2600};
        internal void Solo(string id,string heading,string message)
        {
            var gesture=BehaviorBook.Gestures.FirstOrDefault(g=>g.Key==id);
            if(gesture!=null){
                Play(new[]{new BehaviorStep(id,gesture.Ms)},heading,message);
                return;
            }
            int slot=Array.IndexOf(ActionIndex.Slots,id);
            if(slot<0)return;
            Begin(Scene.Clip,heading,message,Lengths[slot]/1000d,()=>Solo(id,heading,message));
            now.Text=title(id);
            action=ActionIndex.PreviewId(slot);
        }
        internal void Play(IEnumerable<BehaviorStep> items,string heading,string reason)
        {
            // Edits made during a preview apply to the next audition.
            var copy=items.Select(x=>new BehaviorStep(x.Action,x.Ms)).ToArray();
            Begin(Scene.Sequence,heading,reason,copy.Sum(x=>x.Ms)/1000d,()=>Play(copy,heading,reason));
            sequence=copy;
            name=heading;
            index=0;stepStart=0;
            EnterStep();
        }
        void EnterStep()
        {
            string id=sequence[index].Action;
            var gesture=BehaviorBook.Gestures.FirstOrDefault(g=>g.Key==id);
            action=gesture!=null?gesture.Pose:id=="wait"?0:RigEditor.PlayId(id);
            now.Text=(index+1)+" / "+sequence.Length+"    "+title(id);
            hint.Text=name;
        }
        internal void ShowFolder()
        {
            Begin(Scene.Folder,"图标捉迷藏","示例文件夹  ·  藏到图标后，探头张望，再从前方绕回。",9,ShowFolder);
            action=26;
            Panel.SetZIndex(folder,-1);
            folder.Visibility=Visibility.Visible;
            now.Text="靠近  ›  探头  ›  绕圈";
            hint.Text="训练场示意 · 不读取桌面图标";
        }

        internal void Pointer(string choice)
        {
            string id=global=="none" || choice=="global"?global:choice;
            pointerCode=id=="laser"?1:id=="bait"?2:id=="wand"?3:4;
            string message=global=="none"?"全局已关闭道具。保存的选择会在全局开启后生效。":
                choice=="global"?"预览使用已保存的全局指针。":"移动鼠标试试，指针仅在预览范围内跟随。";
            Begin(Scene.Pointer,"指针预览",message,0,()=>Pointer(choice));
            action=17;
            now.Text=pointerCode==1?"激光点":pointerCode==2?"鱼饵":pointerCode==3?"逗猫棒":"仅系统指针";
            hint.Text="把鼠标移入画面";
            if(id==null || !id.StartsWith("png:",StringComparison.Ordinal))return;
            try {
                if(custom.Source==null){
                    string stem=id.Substring(4);
                    if(stem.Length<1 || stem.Length>32 || stem.IndexOfAny(Path.GetInvalidFileNameChars())>=0)
                        throw new InvalidDataException("指针名称无效。");
                    string file=Path.Combine(Packs.Root,"Pointers","prop-"+stem+".png");
                    byte[] png=Convert.FromBase64String(Sticker.Import(Packs.ReadBytes(file,Sticker.MaxBytes)));
                    using(var stream=new MemoryStream(png)){
                        var image=new BitmapImage();
                        image.BeginInit();
                        image.StreamSource=stream;
                        image.CacheOption=BitmapCacheOption.OnLoad;
                        image.DecodePixelWidth=96;
                        image.EndInit();
                        image.Freeze();
                        custom.Source=image;
                    }
                }
                custom.Visibility=Visibility.Visible;
                now.Text="自定义  /  "+id.Substring(4);
            } catch(Exception error){Explain("无法预览全局指针。"+error.Message);}
        }

        void Tick(object sender,EventArgs e)
        {
            double time=clock.Elapsed.TotalSeconds;
            if(!Stage.Due(time,sceneType==Scene.Rest?Math.Max(.033,budget):budget,ref scheduled))return;
            try {
                Draw(time);
                double work=Math.Min(.1,clock.Elapsed.TotalSeconds-time);
                budget+=(1.14*work-budget)*(work>budget?.24:.12);
            } catch(Exception error){
                failed=true;
                Sync(null,null);
                Explain("预览已暂停。"+error.Message);
            }
        }

        // One reusable surface and one native call per presentation tick.
        // RigPhase 5..6 selects the same normalized sampler as desktop contact.
        void Draw(double time)
        {
            double t=Math.Max(0,time-start);
            if(duration>0 && t>=duration){
                string completed=now.Text;
                Rest();
                now.Text=completed+"  ·  已完成";
                progress.ScaleX=1;t=0;
            } else if(duration>0)progress.ScaleX=t/duration;
            double phase=sceneType==Scene.Rest?5:0;
            if(sceneType==Scene.Clip && (action>=11 || action==0 || action==3 || action==5 || action==7))
                phase=5+Math.Min(.999999,t/duration);
            if(sceneType==Scene.Sequence){
                while(index+1<sequence.Length && t>=stepStart+sequence[index].Ms/1000d){
                    stepStart+=sequence[index].Ms/1000d;
                    index++;EnterStep();
                }
                t-=stepStart;
                phase=5+Math.Min(.999999,t*1000/sequence[index].Ms);
            }
            var frame=new NativePreview.Frame{
                Time=t,Delta=Math.Max(.0001,Math.Min(.1,time-last)),RigPhase=phase,Action=action,
                Distance=options.Distance,Response=options.Response,Sleep=options.Sleep,Outline=options.Outline?1:0,
                Size=100,Cat3D=1,Prop=action==17?pointerCode:action>=8 && action<=10?1:4,
                BoostPercent=options.BoostPercent,PortalClicks=options.PortalClicks
            };
            if(sceneType==Scene.Pointer){
                bool png=custom.Visibility==Visibility.Visible;
                if(surface.IsMouseOver || png){
                    var p=surface.IsMouseOver?Mouse.GetPosition(surface):new Point(390+212*Math.Sin(t*1.3),235-62*Math.Sin(t*2.6));
                    frame.X=(int)p.X;frame.Y=(int)p.Y;
                    frame.Live=1;
                    if(png){Canvas.SetLeft(custom,p.X-25);Canvas.SetTop(custom,p.Y-25);}
                }
            }
            cat.Opacity=view.Draw(bitmap,frame,options.QuietRadius,options.FocusWeight);
            last=time;
        }


        // Match desktop/touch/hit.rs using the native standing sample's
        // center, spine angle and scale. Only the down edge reads one pixel.
        const double Scale=4.2;
        internal static string Zone(Point p,byte alpha)
        {
            if(alpha<175)return null;
            double x=(p.X-Math.Round(390+14*Scale))/Scale,y=(p.Y-Math.Round(235+5*Scale))/Scale;
            if(x*x+(y+3)*(y+3)<=225)return "head";
            double dx=-26*Math.Cos(.24),dy=2-26*.52269*Math.Sin(.24);
            double f=Math.Max(0,Math.Min(1,(x*dx+y*dy)/(dx*dx+dy*dy)));
            x-=dx*f;y-=dy*f;
            return x*x+y*y<=169?"body":null;
        }
        internal static string Gesture(string area,double distance)
        {
            if(area==null || distance>70*Scale)return null;
            return area+(distance>=6*Scale?"Stroke":"Tap");
        }
        void Down(object sender,MouseButtonEventArgs e)
        {
            if(!training)return;
            if(sceneType!=Scene.Rest){Explain("请等这一段结束，或先点停止。");return;}
            if(mode=="companion"){Explain("陪伴模式保持穿透。切换到「互动」或「训练」可以摸猫。");return;}
            press=e.GetPosition(surface);
            if(press.X<0 || press.Y<0 || press.X>=bitmap.PixelWidth || press.Y>=bitmap.PixelHeight)return;
            bitmap.CopyPixels(new Int32Rect((int)press.X,(int)press.Y,1,1),sample,4,0);
            region=Zone(press,sample[3]);
            if(region==null){Explain("请从头部或背部的毛发上开始。");return;}
            reach=0;
            if(!surface.CaptureMouse()){region=null;return;}
            Explain(region=="head"?"头部  ·  松开轻点，按住滑动抚摸。":"背部  ·  松开轻点，按住滑动抚摸。");
            e.Handled=true;
        }
        void Move(object sender,MouseEventArgs e)
        {
            if(region==null)return;
            reach=Math.Max(reach,(e.GetPosition(surface)-press).Length);
        }
        void Up(object sender,MouseButtonEventArgs e)
        {
            if(region==null)return;
            Move(sender,e);
            string key=Gesture(region,reach);
            CancelPress();
            if(key==null)Explain("移动太远，已取消本次抚摸。");
            else trigger(key);
            e.Handled=true;
        }
        void CancelPress()
        {
            region=null;
            if(surface.IsMouseCaptured)surface.ReleaseMouseCapture();
        }
    }
}
