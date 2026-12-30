using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media.Media3D;

namespace MouseFeat
{
    // Dispatch diagram-space positions without touching the user's cursor.
    internal static class RigCanvasChecks
    {
        internal static void Run()
        {
            string data="";
            bool pinned=false;
            var editor=new RigEditor(null,data,json=>{RigEditor.Validate(json);data=json;},s=>{},()=>{});
            editor.PinFrame=()=>pinned=true;
            var root=editor.Root;
            Action<string> click=name=>((Button)root.FindName(name)).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            var head=(Slider)root.FindName("Rig_head");
            var frames=(ComboBox)root.FindName("Keyframe");
            var canvas=(Canvas)root.FindName("Bones");
            var rig=(RigDiagram)canvas.Children[0];
            Checks.Require(rig.Children[0] is Viewport3D && rig.Points.Length==7,"3D scene and seven controls");
            Checks.Require(Math.Abs(rig.Landmark(13).Z-rig.Landmark(16).Z)>8 &&
                Math.Abs(rig.Landmark(19).Z-rig.Landmark(22).Z)>8,"real left/right leg depth");
            var home=rig.Points[0];
            var nose=rig.Landmark(6);
            editor.Orbit(78,15);
            Checks.Require((home-rig.Points[0]).Length>8 && nose==rig.Landmark(6) && data=="",
                "camera orbit changes projection only");
            click("ResetView");
            Checks.Require((home-rig.Points[0]).Length<.01 && data=="","camera reset is non-destructive");
            for(int i=23;i<41;i++)
                Checks.Require(Math.Abs((rig.Landmark(i+1)-rig.Landmark(i)).Length-36.6/18)<.001,
                    "native tail segment length "+i);
            var ids=new[]{"head","spine","front","back","sway"};
            for(int i=0;i<ids.Length;i++){
                var handle=(Thumb)root.FindName("Joint_"+ids[i]);
                var point=new Point(Canvas.GetLeft(handle)+handle.Width/2,Canvas.GetTop(handle)+handle.Height/2);
                editor.BeginHandle(i,point);
                editor.MoveHandle(point+new Vector(2,4),false);
                editor.MoveHandle(point+new Vector(7,12),false);
                editor.EndStroke();
                Checks.Require(data.Contains("\""+ids[i]+"\"") && pinned,"joint handle updates "+ids[i]);
                click("Undo");
                Checks.Require(data=="","undo coalesces a whole drag");
            }
            click("Redo");
            Checks.Require(data.Contains("sway"),"redo recovered tail rotation");
            click("Undo");
            editor.Orbit(-45,28);
            foreach(int i in new[]{5,6}){
                var start=rig.Points[i];
                int channel=RigDiagram.Channels[i];
                var other=rig.Points[channel];
                editor.BeginHandle(i,start);
                editor.MoveHandle(start+new Vector(17,-8),true);
                editor.EndStroke();
                Checks.Require(data.Contains(ids[channel]) && (other-rig.Points[channel]).Length>.05,
                    "opposite paw follows the shared channel in another view");
                click("Undo");
            }
            click("ResetView");
            editor.Load("{\"version\":1,\"clips\":{\"walk\":[{\"head\":0},{\"head\":20}]}}");
            editor.SelectMotion("boost");
            click("Between");
            Checks.Require(head.Value==10 && frames.Items.Count==3 && frames.SelectedIndex==1,"insert Hermite midpoint");
            bool callback=false;
            var assistant=(Button)root.FindName("EditSelectedFrame");
            Checks.Require(assistant.Visibility==Visibility.Collapsed,"no AI entry when the project has no callback");
            editor.EditSelectedFrame=()=>callback=editor.SelectedSlot=="boost" && editor.SelectedFrame==1;
            click("EditSelectedFrame");
            Checks.Require(assistant.Visibility==Visibility.Visible && callback && editor.HasGhost,
                "AI receives the active role and zero-based frame");
            click("Ghost");
            Checks.Require(!editor.HasGhost,"hide previous 3D pose");
            click("Ghost");
            Checks.Require(editor.HasGhost,"show previous 3D pose");
            var field=(TextBox)root.FindName("Value_head");
            field.Text="12.75";
            editor.CommitValue(3);
            Checks.Require(head.Value==12.75 && data.Contains("12.75"),"precise joint entry");
            field.Text="999";
            editor.CommitValue(3);
            Checks.Require(head.Value==12.75,"joint limit leaves the last valid value intact");
            click("Undo");
            Checks.Require(head.Value==10 && frames.SelectedIndex==1,"undo restores selected frame");
            click("Redo");
            for(int i=0;i<16;i++)click("AddFrame");
            var counts=RigEditor.FrameCounts(data);
            Checks.Require(counts[1]==2 && counts[9]==16 && !((Button)root.FindName("Between")).IsEnabled,
                "copy-on-write and the sixteen-frame budget");
            Console.WriteLine("PASS native 3D skeleton, seven handles, orbit, ghosting, AI frame, undo and interpolation");
        }
    }
}
