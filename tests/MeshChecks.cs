using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    internal static class MeshChecks
    {
        static void Hit(Studio s,string name)
        {
            var b=s.Get<Button>(name);
            Checks.Require(b!=null && b.IsEnabled,"button "+name);
            b.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));s.TestFrame();
        }
        static void Reject(Action action,string message)
        {
            try{action();}
            catch(InvalidDataException){return;}
            throw new Exception("Invalid model accepted: "+message);
        }
        internal static void Run(string kit,Pet[] pets,Action<Studio,string> capture)
        {
            string previous=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string root=Path.Combine(previous,"mesh-workshop");
            Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",root);
            try {
                string model=Path.Combine(kit,"examples/dog/dog.glb");
                var dog=Import.Load(model);
                // A portable artifact for the isolated, native --probe process.
                Packs.Export(dog,"build/dog.pet.json");
                var map=MeshAsset.Bindings.Read(dog.Mapping);
                Checks.Require(dog.IsMesh && map.Clips.Length==15 &&
                    map.Clips.Select((clip,i)=>clip.ToLowerInvariant()=="dog_"+Clips.AllStates[i]).All(b=>b),"match 15 Blender Actions");
                Reject(()=>MeshAsset.Import(new byte[128],"坏模型"),"invalid GLB");
                Reject(()=>MeshAsset.Import(new byte[MeshAsset.Limit+1],"大模型"),"size limit");
                var mutated=dog.Copy();
                mutated.Mapping=dog.Mapping.Replace("Dog_Idle","Missing");
                Reject(()=>MeshAsset.Validate(mutated),"missing clip reference");
                mutated.Mapping=dog.Mapping.Replace("\"Yaw\":0","\"Yaw\":280");
                Reject(()=>MeshAsset.Validate(mutated),"invalid yaw");
                mutated.Mapping=dog.Mapping;
                mutated.Animation="not a ZIP";
                Reject(()=>MeshAsset.Validate(mutated),"image and GLB together");

                using(var s=new Studio(pets,new Pet[0],new Options(),(p,o)=>{},()=>{})){
                    s.OpenWorkspace(true);
                    Hit(s,"LibraryPageNav");
                    ((Button)s.Get<WrapPanel>("Cards").Children[2]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                    Checks.Require(s.Get<TextBlock>("MeshCount").Text.Contains("15 / 15"),"demo coverage");
                    s.TestFrame();capture(s,"dog-workshop");
                    int i=0;
                    for(int group=0;group<4;group++){
                        s.SelectGroup(group);
                        var rows=s.Get<StackPanel>("MeshRows").Children.Cast<DockPanel>();
                        foreach(var row in rows.Where(r=>r.Visibility==Visibility.Visible)){
                            var list=(ComboBox)row.Children[1];
                            Checks.Require(list.SelectedIndex>0,"bound action "+i);
                            ((Button)row.Children[0]).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                            s.TestFrame();
                            var view=(WriteableBitmap)s.Get<Image>("Preview").Source;
                            var pixels=new int[view.PixelWidth*view.PixelHeight];
                            view.CopyPixels(pixels,view.PixelWidth*4,0);
                            Checks.Require(pixels.Count(x=>(x>>24)!=0)>1500,"nonempty action "+i);
                            i++;
                        }
                    }
                    Checks.Require(i==15,"15 visible rows");
                    Hit(s,"DogPursuit");Hit(s,"DogSequence");Hit(s,"PauseDemo");Hit(s,"PauseDemo");
                    s.Open(model);
                    var click=(ComboBox)((DockPanel)s.Get<StackPanel>("MeshRows").Children[3]).Children[1];
                    click.SelectedIndex=0;
                    Checks.Require(s.Get<TextBlock>("MeshCount").Text.Contains("14 / 15"),"unmap and fall back");
                    Hit(s,"AutoMap");
                    click.SelectedItem="Dog_Play";
                    s.Get<Slider>("Yaw").Value=25;
                    s.Get<TextBox>("MeshName").Text="试作麦芽";
                    Hit(s,"TestBound"); Hit(s,"MeshUse");
                    var saved=Packs.Custom().Single();
                    var bindings=MeshAsset.Bindings.Read(saved.Mapping);
                    Checks.Require(saved.IsMesh && saved.Name=="试作麦芽" && saved.Mesh==dog.Mesh &&
                        bindings.Clips[3]=="Dog_Play" && bindings.Yaw==25 && !Packs.LoadOptions().Cat3D,"save GLB with mapping");
                    string file=Path.Combine(root,"dog.pet.json");
                    Packs.Export(saved,file);
                    s.Open(file);
                    Checks.Require((string)click.SelectedItem=="Dog_Play" && s.Get<Slider>("Yaw").Value==25,"reload mapping");
                    Hit(s,"TemplateTab");
                    Checks.Require(s.Get<TextBlock>("CoverageLabel").Text.Contains("15 / 15"),"template coverage");
                    s.Get<TextBox>("ProjectName").Text="追光小狗";
                    s.Get<ComboBox>("TemplatePointer").SelectedIndex=1;
                    Hit(s,"EditRig");
                    Checks.Require(s.Get<TextBox>("MeshName").Text=="追光小狗","template name kept on return");
                    Hit(s,"MeshSave");
                    Checks.Require(Packs.Custom().Length==2,"separate copy");
                    var project=new Options();
                    ProjectProfile.Read(Packs.Custom().Single(p=>p.Name=="追光小狗"),project);
                    Checks.Require(project.ScenePointer=="laser","template prop kept on return");
                }
                using(var restored=new Studio(pets,null,Packs.LoadOptions(),(p,o)=>{},()=>{})){
                    Checks.Require(restored.Is3D,"a GLB project opens the 3D library");
                    Hit(restored,"LibraryPageNav");Hit(restored,"Mine");
                    var card=restored.Get<WrapPanel>("Cards").Children.Cast<Button>().Single(
                        b=>System.Windows.Automation.AutomationProperties.GetName(b)=="试作麦芽");
                    card.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                    Hit(restored,"RigTab");
                    Checks.Require(restored.Get<Slider>("Yaw").Value==25,"restored GLB from the library");
                    Hit(restored,"FollowTab"); Hit(restored,"ActivityTab"); Hit(restored,"PreviewRandom");
                }
                Console.WriteLine("PASS GLB import, 15 skinned actions, mapping, fallback, native preview, export, personal library and restore");
            }finally{Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",previous);}
        }
    }
}
