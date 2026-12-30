using System;
using System.Collections.Generic;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        // This entry point accepts rig slots only. GLB animations are
        // authored in the model's own armature, not this cat's five axes.
        internal bool OpenJointAction(string slot)
        {
            int index=RigEditor.PlayId(slot);
            if(index<0 || !is3D || atHome || pet==null || pet.IsMesh || scene==2)return false;
            ShowRig();
            Play(index);
            Rig.PinFrame();
            stage.Render(options,true);
            return true;
        }

        void ConnectJointEditor()
        {
            Rig.PinFrame=()=>{
                locked=true;
                Btn("FrameLock").Content="播放";
                SyncKey();
            };
        }
    }

    internal sealed partial class RigEditor
    {
        internal Action PinFrame;
        readonly Thumb[] handles=new Thumb[RigDiagram.Channels.Length];
        readonly RigDiagram diagram=new RigDiagram();
        Canvas canvas;
        int activeBone;
        bool ghost=true;
        Point orbitStart;
        bool orbiting;
        int handleIndex;

        // Keep at most 32 bounded JSON snapshots across *all* operations.
        // One continuous drag produces one undo step, not one per pixel.
        sealed class Snapshot
        {
            internal string Json,Slot;
            internal int Index;
        }
        readonly List<Snapshot> undo=new List<Snapshot>(),redo=new List<Snapshot>();
        bool grouping,recorded;
        Snapshot SnapshotNow()
        {
            return new Snapshot{Json=rig.IsDefault?"":rig.Json(),Slot=key,Index=frame};
        }
        void BeginStroke(){grouping=true;recorded=false;}
        internal void EndStroke(){grouping=recorded=false;diagram.Lock(false);}
        void HistoryButtons()
        {
            Get<Button>("Undo").IsEnabled=undo.Count>0;
            Get<Button>("Redo").IsEnabled=redo.Count>0;
        }
        void Remember()
        {
            if(grouping && recorded)return;
            undo.Add(SnapshotNow());
            if(undo.Count>32)undo.RemoveAt(0);
            redo.Clear();
            recorded=grouping;
            HistoryButtons();
        }
        void StepBack(bool forward)
        {
            if(grouping)return;
            var from=forward?redo:undo;
            if(from.Count==0)return;
            var saved=from[from.Count-1];
            var next=new Reader(saved.Json).Read();
            (forward?undo:redo).Add(SnapshotNow());
            from.RemoveAt(from.Count-1);
            rig=next;key=saved.Slot;frame=saved.Index;
            Refresh();
            preview(key);
            Publish(false);
            HistoryButtons();
        }

        // The same cyclic Hermite midpoint used by native/src/rig.rs.
        // Harmonic slopes stay between the neighboring authored extrema.
        static double Slope(double a,double b){return a*b<=0?0:2*a*b/(a+b);}
        static double[] Midpoint(List<double[]> keys,int index)
        {
            int n=keys.Count;
            var a=keys[(index+n-1)%n];
            var b=keys[index];
            var c=keys[(index+1)%n];
            var d=keys[(index+2)%n];
            var result=new double[Bones.Length];
            for(int j=0;j<result.Length;j++){
                double u=b[j]-a[j],v=c[j]-b[j],w=d[j]-c[j];
                double sample=(b[j]+c[j])/2+(Slope(u,v)-Slope(v,w))/8;
                result[j]=Math.Round(Math.Max(-Limits[j],Math.Min(Limits[j],sample)),3);
            }
            return result;
        }

        void ConnectValue(int i,Slider slider,TextBox input)
        {
            slider.PreviewMouseLeftButtonDown+=(s,e)=>BeginStroke();
            slider.AddHandler(UIElement.MouseLeftButtonUpEvent,new MouseButtonEventHandler((s,e)=>EndStroke()),true);
            slider.LostMouseCapture+=(s,e)=>EndStroke();
            input.GotKeyboardFocus+=(s,e)=>input.SelectAll();
            input.LostKeyboardFocus+=(s,e)=>CommitValue(i);
            input.PreviewKeyDown+=(s,e)=>{
                if(e.Key==Key.Enter){CommitValue(i);input.SelectAll();}
                else if(e.Key==Key.Up || e.Key==Key.Down){
                    Adjust(slider,e.Key==Key.Up?1:-1);
                    input.SelectAll();
                }else return;
                e.Handled=true;
            };
        }
        internal void CommitValue(int i)
        {
            if(syncing)return;
            var slider=sliders[i];
            var input=amounts[i];
            string text=input.Text.Trim().TrimEnd('°','%');
            // Do not silently round an imported high-precision number on blur.
            if(text==Number(slider.Value))return;
            double n;
            if((Double.TryParse(text,NumberStyles.Float,CultureInfo.CurrentCulture,out n) ||
                Double.TryParse(text,NumberStyles.Float,CultureInfo.InvariantCulture,out n)) &&
                n>=slider.Minimum && n<=slider.Maximum)
                slider.Value=Math.Round(n,3);
            else Message(Labels[i]+"允许 "+slider.Minimum+" 至 "+slider.Maximum,true);
            input.Text=Number(slider.Value);
        }
        static void Adjust(Slider slider,int direction)
        {
            double step=(Keyboard.Modifiers&ModifierKeys.Shift)!=0?.1:1;
            double value=Math.Round(slider.Value+direction*step,3);
            slider.Value=Math.Max(slider.Minimum,Math.Min(slider.Maximum,value));
        }

        void SetupRigging()
        {
            canvas=Get<Canvas>("Bones");
            diagram.Width=canvas.Width;diagram.Height=canvas.Height;
            diagram.IsHitTestVisible=false;
            canvas.Children.Add(diagram);
            for(int i=0;i<handles.Length;i++)AddHandle(i);
            canvas.MouseLeftButtonDown+=(s,e)=>{
                if(e.OriginalSource!=canvas || grouping)return;
                canvas.Focus();
                orbitStart=e.GetPosition(canvas);
                orbiting=canvas.CaptureMouse();
                e.Handled=true;
            };
            canvas.MouseMove+=(s,e)=>{
                if(!orbiting || !canvas.IsMouseCaptured)return;
                var next=e.GetPosition(canvas);
                Orbit((orbitStart.X-next.X)*.7,(next.Y-orbitStart.Y)*.6);
                orbitStart=next;
            };
            canvas.MouseLeftButtonUp+=(s,e)=>{
                if(orbiting && canvas.IsMouseCaptured)canvas.ReleaseMouseCapture();
            };
            canvas.LostMouseCapture+=(s,e)=>orbiting=false;
            canvas.PreviewKeyDown+=(s,e)=>{
                if(!canvas.IsKeyboardFocused)return;
                if(e.Key==Key.Left || e.Key==Key.Right)Orbit(e.Key==Key.Left?-10:10,0);
                else if(e.Key==Key.Up || e.Key==Key.Down)Orbit(0,e.Key==Key.Up?10:-10);
                else return;
                e.Handled=true;
            };
            Get<Button>("ResetView").Click+=(s,e)=>{diagram.ResetView();PlaceHandles();};
            Get<Button>("EditSelectedFrame").Click+=(s,e)=>Try(()=>{
                if(EditSelectedFrame!=null)EditSelectedFrame();
            });
            Get<Button>("Ghost").Click+=(s,e)=>{ghost=!ghost;UpdateBones();};
            Get<Button>("Undo").Click+=(s,e)=>Try(()=>StepBack(false));
            Get<Button>("Redo").Click+=(s,e)=>Try(()=>StepBack(true));
            Root.PreviewKeyDown+=(s,e)=>{
                if((Keyboard.Modifiers&ModifierKeys.Control)==0)return;
                var input=e.OriginalSource as TextBox;
                if(input!=null && input.IsKeyboardFocused && input.CanUndo)return;
                if(e.Key==Key.Z || e.Key==Key.Y){
                    Try(()=>StepBack(e.Key==Key.Y || (Keyboard.Modifiers&ModifierKeys.Shift)!=0));
                    e.Handled=true;
                }
            };
            HistoryButtons();
        }
        void AddHandle(int j)
        {
            int channel=RigDiagram.Channels[j];
            var thumb=handles[j]=new Thumb{Style=(Style)Root.FindResource("JointHandle")};
            string label=Labels[channel+Shapes.Length];
            if(channel==2 || channel==3)label+=(j>=5?"右侧":"左侧")+" · 双侧联动";
            Root.RegisterName("Joint_"+Bones[channel]+(j>=5?"_right":""),thumb);
            System.Windows.Automation.AutomationProperties.SetName(thumb,label);
            thumb.ToolTip=label+" · 拖动调整，方向键微调，双击归零";
            canvas.Children.Add(thumb);
            var slider=sliders[channel+Shapes.Length];
            thumb.GotKeyboardFocus+=(s,e)=>{activeBone=channel;handleIndex=j;UpdateBones();};
            thumb.PreviewMouseLeftButtonDown+=(s,e)=>{
                thumb.Focus();
                if(e.ClickCount==2){slider.Value=0;e.Handled=true;}
            };
            thumb.DragStarted+=(s,e)=>BeginHandle(j,Mouse.GetPosition(canvas));
            thumb.DragDelta+=(s,e)=>MoveHandle(Mouse.GetPosition(canvas),(Keyboard.Modifiers&ModifierKeys.Shift)!=0);
            thumb.DragCompleted+=(s,e)=>EndStroke();
            thumb.PreviewKeyDown+=(s,e)=>{
                if(e.Key==Key.Right || e.Key==Key.Up)Adjust(slider,1);
                else if(e.Key==Key.Left || e.Key==Key.Down)Adjust(slider,-1);
                else if(e.Key==Key.Home)slider.Value=0;
                else return;
                e.Handled=true;
            };
        }

        internal void Orbit(double horizontal,double vertical)
        {
            diagram.Orbit(horizontal,vertical);
            PlaceHandles();
        }
        internal bool HasGhost {get{return diagram.HasGhost;}}
        internal void BeginHandle(int j,Point cursor)
        {
            handleIndex=j;
            activeBone=RigDiagram.Channels[j];
            var angles=new double[Bones.Length];
            for(int i=0;i<Bones.Length;i++)angles[i]=sliders[i+Shapes.Length].Value;
            diagram.BeginDrag(j,cursor,angles,Limits[activeBone]);
            BeginStroke();
            if(PinFrame!=null)PinFrame();
            UpdateBones();
        }
        internal void MoveHandle(Point cursor,bool fine)
        {
            double value=diagram.DragValue(cursor);
            var slider=sliders[activeBone+Shapes.Length];
            slider.Value=Math.Max(slider.Minimum,Math.Min(slider.Maximum,Math.Round(value,fine?1:0)));
        }
        void PlaceHandles()
        {
            for(int j=0;j<handles.Length;j++){
                var p=diagram.Points[j];
                var thumb=handles[j];
                Canvas.SetLeft(thumb,p.X-thumb.Width/2);
                Canvas.SetTop(thumb,p.Y-thumb.Height/2);
                bool active=RigDiagram.Channels[j]==activeBone;
                Panel.SetZIndex(thumb,active && handleIndex==j?3:active?2:1);
                thumb.Background=active?RigDiagram.Selected:Ink;
            }
        }
        void UpdateBones()
        {
            string source=rig.Source(key);
            var keys=source==null?null:rig.Clips[source];
            var current=keys==null?RigDiagram.Neutral:keys[frame];
            var prev=ghost && keys!=null && keys.Count>1?keys[(frame+keys.Count-1)%keys.Count]:null;
            diagram.Pose(PlayId(key),frame,keys==null?1:keys.Count,rig.Scale,current,prev);
            PlaceHandles();
            Get<TextBlock>("JointName").Text="3D  /  "+Labels[Shapes.Length+activeBone]+"  "+Number(current[activeBone])+"°";
            var toggle=Get<Button>("Ghost");
            toggle.Background=prev==null?Brushes.Transparent:Inactive;
            toggle.Foreground=prev==null?Ink:Accent;
            toggle.Content=prev==null?"叠影":"✓ 叠影";
        }
    }
}
