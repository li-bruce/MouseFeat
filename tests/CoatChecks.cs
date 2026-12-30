using System;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    internal static class CoatChecks
    {
        static byte[] Pixels(Pet pet,bool model)
        {
            BitmapSource image=Stage.Portrait(pet,0,0,model,"",2);
            var bytes=new byte[image.PixelWidth*image.PixelHeight*4];
            image.CopyPixels(bytes,image.PixelWidth*4,0);
            return bytes;
        }
        internal static void Run()
        {
            var source=Packs.BuiltIns()[0];
            var editor=new Studio.CoatEditor(null,source,true,"");
            var page=editor.Page;
            try{
                Action<string> click=name=>((Button)page.FindName(name)).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                editor.AppendStroke(new[]{34,23,61,23,50,32});
                click("Body");
                editor.AppendStroke(new[]{24,27,62,60});
                var pair=editor.Draft.Coat;
                Checks.Require(CoatStyle.Read(pair).Strokes.Length==2 && editor.Changed && String.IsNullOrEmpty(source.Coat),"paint draft is independent");
                click("ClearLayer");
                Checks.Require(CoatStyle.Read(editor.Draft.Coat).Strokes.Single().Area=="face","clear current paint layer");
                click("Undo");
                Checks.Require(editor.Draft.Coat==pair,"undo whole stroke");
                click("Redo");
                click("Undo");
                var traits=((StackPanel)page.FindName("Traits")).Children;
                for(int k=0;k<3;k++)((ComboBox)((DockPanel)traits[k]).Children[1]).SelectedIndex=k==0?1:2;
                var sample=editor.Draft;
                var style=CoatStyle.Read(sample.Coat);
                Checks.Require(style.Eyes=="slit" && style.Hat=="crown" && style.Charm=="bow","face and prop changes");
                var file=Path.Combine(Path.GetTempPath(),Guid.NewGuid().ToString("N")+".pet.json");
                try{
                    Packs.Export(sample,file);
                    var copy=Packs.Read(file);
                    var bundle=new JavaScriptSerializer().Serialize(Studio.CoatFile.From(copy));
                    var applied=Studio.CoatFile.Apply(source,bundle);
                    Checks.Require(copy.Coat==sample.Coat && applied.Coat==sample.Coat,"coat archive and portable pet roundtrip");
                    foreach(bool model in new[]{true,false}){
                        var before=Pixels(source,model);
                        var after=Pixels(copy,model);
                        var withInk=source.Copy();withInk.Coat=pair;
                        var plain=source.Copy();plain.Coat=CoatStyle.Write(new CoatStyle());
                        Checks.Require(!before.SequenceEqual(after) && !Pixels(withInk,model).SequenceEqual(Pixels(plain,model)),"painted pixels "+model);
                    }
                }finally{if(File.Exists(file))File.Delete(file);}
                foreach(var invalid in new[]{pair.Replace("face","url"),pair.Replace("34","134"),pair.Replace("34,","")}){
                    try{CoatStyle.Read(invalid);throw new Exception("accepted invalid coat");}
                    catch(InvalidDataException){}
                }
            }finally{page.Close();}
            Console.WriteLine("PASS coat layers, brush history, appearance parts, bounded exchange and native 2D/3D rendering");
        }
    }
}
