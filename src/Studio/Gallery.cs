using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    // The shelf owns only thumbnails and identities. Load an imported movie
    // after a selection, and release its playback buffers on the next change.
    internal sealed partial class Studio
    {
        readonly LibraryIndex catalog=new LibraryIndex();
        bool largeCovers;
        BitmapSource DogPortrait()
        {
            const string key="3D:0:demo:麦芽";
            BitmapSource image;
            if(!portraits.TryGetValue(key,out image)){
                var dog=MeshAsset.Import(Import.Resource("kit/examples/dog/dog.glb"),"麦芽");
                portraits[key]=image=Stage.Portrait(dog,density:3);
            }
            return image;
        }

        // Catalog entries carry identity and a cached portrait only. Never
        // decode all personal GLBs or animation packs when filtering a shelf.
        void Cards(bool reveal=true)
        {
            var container=Get<WrapPanel>("Cards");
            container.Children.Clear();
            string query=Get<TextBox>("Search").Text.Trim();
            var saved=library.Skip(originals.Length).Where(x=>Model(x)==is3D).ToArray();
            var scenes=presets.Where(x=>is3D==(x.Scene=="laser" && x.Cat3D)).ToArray();
            int count=saved.Length+scenes.Length;
            largeCovers=is3D && (mine?count<=3:count==0);
            Btn("All").Content="全部  "+(workspace.Count(this)+count);
            Btn("Mine").Content="个人库  "+count;
            foreach(var b in new[]{Btn("All"),Btn("Mine")}){
                bool active=(b.Name=="Mine")==mine;
                b.Background=Color(active?"#DEEFE7":"Transparent");
                b.Foreground=Color(active?"#12624E":"#5B716A");
            }
            if(!mine)workspace.Populate(this,query);
            foreach(var item in saved)AddCard(item,0,null,false,query);
            foreach(var opt in scenes)AddCard(originals[0],Array.IndexOf(SceneKeys,opt.Scene),opt,false,query);
            bool empty=container.Children.Count==0;
            Panel("Empty").Visibility=empty?Visibility.Visible:Visibility.Collapsed;
            if(empty){
                Label("LibraryStatus").Text=query!=""?"没有匹配的作品":"还没有 "+ModeName+" 个人作品";
                Label("EmptyHint").Text=query!=""?"试试其他名称，或清空搜索。":"导入自己的素材，或打开一个示例并另存到个人库。";
            }
            if(!reveal)Get<ScrollViewer>("Shelf").ScrollToTop();
        }

        void AddCard(Pet item,int mode,Options preset,bool dog,string query)
        {
            bool personal=preset!=null || (!dog && mode==0 && Personal(item));
            string title=dog?"麦芽":preset!=null?preset.SceneName:mode>0?SceneTitles[mode]:item.Name;
            if(title.IndexOf(query,StringComparison.OrdinalIgnoreCase)<0)return;
            bool active=!dog && Same(title,SavedName) && Active3D()==is3D;
            string key=ModeName+":"+mode+":"+(personal?"custom:":"builtin:")+title;
            int prop=preset==null?0:Array.IndexOf(Props,preset.ScenePointer)+1;
            BitmapSource img;
            bool model,sprite;
            if(dog){
                img=DogPortrait();
                sprite=false;
            }else if(!catalog.Thumbnail(item,out img,out model,out sprite)){
                sprite=Sprite(item);
                if(!portraits.TryGetValue(key,out img)){
                    var opt=preset??new Options();
                    if(personal && mode==0)ProjectProfile.Read(item,opt);
                    portraits[key]=img=Stage.Portrait(item,mode,prop,is3D,opt.CatRig,personal?1:is3D?3:2);
                }
            }
            string label=mode>0?"互动场景":dog?"GLB 模型":sprite?"逐帧动画":is3D?(personal?"3D 作品":"关节动画"):personal?"2D 作品":"实时动画";
            string tint=mode==2?"#DDF0F6":mode==1?"#FCE5DE":dog?"#FAEAD2":
                title=="枫糖"?"#FBEBCF":title=="雪绒"?"#F4E6F0":sprite?"#E4E9FA":is3D?"#E7E5FA":"#DDF1E9";
            var body=new Grid();
            body.RowDefinitions.Add(new RowDefinition());
            body.RowDefinitions.Add(new RowDefinition{Height=new GridLength(57)});
            var art=new Grid{ClipToBounds=true};
            body.Children.Add(new Border{Background=Color(tint),CornerRadius=new CornerRadius(14,14,0,0),Child=art});
            // Decorative marks sit outside the image. The artwork itself is
            // the real preview, so imported poses match the editing stage.
            var marks=new System.Windows.Shapes.Path{
                Data=Geometry.Parse("M62,36 Q64,45 71,46 Q64,47 62,56 Q60,47 53,46 Q60,45 62,36 M248,77 Q250,89 259,90 Q250,91 248,103 Q246,91 237,90 Q246,89 248,77 M264,66 Q265,72 270,73 Q265,74 264,80 Q263,74 258,73 Q263,72 264,66"),
                Fill=Brushes.White,Opacity=.85,Width=312,Height=122,
                HorizontalAlignment=HorizontalAlignment.Center,VerticalAlignment=VerticalAlignment.Center};
            art.Children.Add(marks);
            var image=new Image{Source=img,Stretch=Stretch.Uniform,MaxHeight=largeCovers?241:130,Margin=new Thickness(10,3,10,3)};
            RenderOptions.SetBitmapScalingMode(image,BitmapScalingMode.HighQuality);
            art.Children.Add(image);
            if(active || personal)art.Children.Add(new Border{
                Background=Color(active?"#176C59":"#ECFFFFFF"),CornerRadius=new CornerRadius(6),
                Margin=new Thickness(11),HorizontalAlignment=HorizontalAlignment.Left,VerticalAlignment=VerticalAlignment.Top,
                Padding=new Thickness(9,4,9,4),Child=new TextBlock{Text=active?"使用中":"个人",FontSize=11,
                    Foreground=active?Brushes.White:Color("#466359")}});
            var info=new DockPanel{Margin=new Thickness(16,0,16,0),VerticalAlignment=VerticalAlignment.Center};
            var arrow=new System.Windows.Shapes.Path{Data=Geometry.Parse("M1,1 L6,6 1,11"),Stroke=Color("#68847A"),StrokeThickness=1.6,
                VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(16,0,3,0)};
            DockPanel.SetDock(arrow,Dock.Right);info.Children.Add(arrow);
            var caption=new TextBlock{Text=label,Foreground=Color("#64756F"),FontSize=12,VerticalAlignment=VerticalAlignment.Center};
            DockPanel.SetDock(caption,Dock.Right);info.Children.Add(caption);
            info.Children.Add(new TextBlock{Text=title,FontSize=16,FontWeight=FontWeights.SemiBold,TextTrimming=TextTrimming.CharacterEllipsis,
                Margin=new Thickness(0,0,6,0),VerticalAlignment=VerticalAlignment.Center});
            Grid.SetRow(info,1);body.Children.Add(info);
            var button=new Button{Style=(Style)win.FindResource("Card"),Content=body,Height=largeCovers?400:194,
                BorderBrush=Color(active?"#5CA58F":"#DFE6E2"),ToolTip="打开「"+title+"」"};
            var container=Get<WrapPanel>("Cards");
            System.Windows.Automation.AutomationProperties.SetName(button,title);
            System.Windows.Automation.AutomationProperties.SetAutomationId(button,preset!=null?"CustomScene"+container.Children.Count:dog?"DogCard":mode==1?"LaserCard":mode==2?"FishCard":"PetCard"+container.Children.Count);
            button.Click+=(s,e)=>Try(()=>{
                if(dog){LoadDog();return;}
                Choose(catalog.Resolve(item),false,mode,preset);
            });
            container.Children.Add(button);
        }
        internal void RemovePersonal()
        {
            if(scene!=0){
                string name=options.SceneName;
                if(String.IsNullOrEmpty(name))throw new InvalidOperationException("内置场景不能移除。");
                if(Same(name,committed.SceneName))throw new InvalidOperationException("这个场景正在使用。请先应用另一张卡片。");
                LocalScenes.Remove(name);
                presets.RemoveAll(p=>Same(p.SceneName,name));
            } else {
                if(imported || !Personal(baseline))throw new InvalidOperationException("只能移除已保存的自制桌宠。");
                if(Same(baseline.Name,committed.Selected))throw new InvalidOperationException("这只桌宠仍在使用中。请先应用另一只普通桌宠。");
                Packs.Remove(baseline);
                catalog.Forget(baseline.Name);
                library.RemoveAll(p=>Same(p.Name,baseline.Name));
            }
            mine=false;
            portraits.Clear();
            LibraryHome();
        }

    }
}
