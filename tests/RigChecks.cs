using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;

namespace MouseFeat
{
    internal static class RigChecks
    {
        static void Reject(string json)
        {
            try { RigEditor.Validate(json); }
            catch(InvalidDataException) { return; }
            throw new Exception("Rig validation accepted invalid input");
        }
        static void Click(FrameworkElement root,string name)
        {
            ((Button)root.FindName(name)).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        }
        internal static void Run()
        {
            RigEditor.Validate("");
            Checks.Require(RigEditor.FrameCounts("").SequenceEqual(new int[15]),"no authored poses");
            var sparse=RigEditor.FrameCounts("{\"version\":1,\"clips\":{\"walk\":[{}],\"play\":[{},{}]}}");
            Checks.Require(sparse.Length==15 && sparse[1]==1 && sparse[14]==2 && sparse.Sum()==3,"frame counts exclude inherited poses");
            RigEditor.Validate("{\"version\":1}");
            RigEditor.Validate("{\"version\":1,\"body\":0.75,\"legs\":1.25,\"tail\":1,\"clips\":{\"portal\":[{\"sway\":-60}]}}");
            foreach(string json in new[]{"{}","[]","null","{\"version\":1,}","{\"version\":1.0}",
                "{\"version\":1,\"version\":1}","{\"version\":1,\"body\":0.74}",
                "{\"version\":1,\"clips\":{\"idle\":[]}}","{\"version\":1,\"clips\":{\"jump\":[{}]}}",
                "{\"version\":1,\"clips\":{\"idle\":[{\"head\":31}]}}",
                "{\"version\":1,\"clips\":{\"idle\":[{\"head\":true}]}}",
                "{\"version\":1,\"clips\":{\"idle\":[{\"back\":4,\"back\":5}]}}",
                "{\"version\":1,\"clips\":{\"idle\":["+String.Join(",",Enumerable.Repeat("{}",17))+"]}}",
                "{\"version\":1}" + new string(' ',RigEditor.MaxBytes)})Reject(json);

            string jsonOut="", motion="";
            int count=0;
            var editor=new RigEditor(null,"",s=>{RigEditor.Validate(s);jsonOut=s;},s=>motion=s,()=>count++);
            var root=editor.Root;
            var motions=(ComboBox)root.FindName("Motion");
            var frames=(ComboBox)root.FindName("Keyframe");
            var head=(Slider)root.FindName("Rig_head");
            var tail=(Slider)root.FindName("Rig_tail");
            Checks.Require(motions.Items.Count==15 && !frames.IsEnabled,"built-in 3D actions");
            Click(root,"Example");
            Checks.Require(jsonOut.Length>0 && motion.Length>0,"embedded rig example");
            Checks.Require(((TextBlock)root.FindName("Coverage")).Text.Contains("15 / 15"),"complete 3D demo");
            for(int i=0;i<Clips.FreeStates.Length;i++){
                motions.SelectedIndex=11+i;
                Checks.Require(motion==Clips.FreeStates[i] && frames.Items.Count>=4,"free pose "+motion);
                Checks.Require(((TextBlock)root.FindName("Hint")).Text.Contains(Clips.FreeTitles[i]),"free editing hint");
            }
            editor.Load("{\"version\":1,\"clips\":{\"stretch\":[{\"head\":8}]}}");
            Checks.Require(motion=="stretch" && head.Value==8,"standalone stretch");
            editor.SelectMotion("look");
            Checks.Require(!frames.IsEnabled && head.Value==0,"procedural fallback for missing look");
            editor.Load("{\"version\":1,\"clips\":{\"walk\":[{\"head\":9},{\"sway\":14}]}}");
            Checks.Require(motion=="walk" && head.Value==9,"preview imported motion");
            motions.SelectedIndex=9;
            Checks.Require(motion=="boost" && head.Value==9 && frames.Items.Count==2,"boost inherits walk");
            head.Value=20;
            editor.SelectMotion("walk");
            Checks.Require(head.Value==9 && motion=="boost","independent inherited edit and silent selection");
            editor.SelectMotion("boost");
            Click(root,"AddFrame");
            Checks.Require(frames.Items.Count==3 && frames.SelectedIndex==1 && head.Value==20,"clone keyframe");
            Click(root,"RemoveFrame");
            tail.Value=115;
            string saved=jsonOut;
            Click(root,"ResetRig");
            Checks.Require(jsonOut=="" && tail.Value==100,"rig reset");
            editor.Load(saved);
            editor.SelectMotion("boost");
            Checks.Require(frames.SelectedIndex==0 && frames.Items.Count==2,"rig roundtrip frames");
            Checks.Require(head.Value==20,"rig roundtrip head "+head.Value.ToString("R"));
            Checks.Require(tail.Value==115,"rig roundtrip tail "+tail.Value.ToString("R"));
            Click(root,"ClearClip");
            Checks.Require(head.Value==9,"restore inherited keyframe");
            Click(root,"ApplyRig");
            Checks.Require(count==1,"apply only on request");
            Console.WriteLine("PASS 3D rig validation, joint sliders, partial clips, fallback, editing and export roundtrip");
        }
    }
}
