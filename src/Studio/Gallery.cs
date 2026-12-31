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
        // Both the home hero and the shelf use the same preferences as the
        // scene editor. Read an inactive preset only on a thumbnail cache miss.
        void InvalidateSceneArt()
        {
            playMode=null;
            foreach(string key in portraits.Keys.Where(k=>k.StartsWith("2D:1:") || k.StartsWith("2D:2:") ||
                k.StartsWith("3D:1:") || k=="3D:0:builtin:黑炭").ToArray())portraits.Remove(key);
        }
        BitmapSource FullCatPortrait(int density)
        {
            var opt=CaseOptions(fullCat,false,0,null,true);
            return Stage.Portrait(fullCat,1,stage.PointerCode(opt.ScenePointer),true,opt.CatRig,density);
        }
        BitmapSource ScenePortrait(int mode,Options preset,int density)
        {
            var opt=CaseOptions(originals[0],false,mode,preset,is3D);
            return Stage.Portrait(originals[0],mode,stage.PointerCode(opt.ScenePointer),is3D,opt.CatRig,density);
        }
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
            Label("LibraryCurrent").Text="桌面正在使用   "+DesktopSummary;
            Btn("All").Content="全部  "+(workspace.Count(this)+count);
            Btn("Mine").Content="个人库  "+count;
            Btn("BuiltIn").Content="内置  "+workspace.Count(this);
            if(mine)builtInOnly=false;
            foreach(var b in new[]{Btn("All"),Btn("Mine"),Btn("BuiltIn")}){
                bool active=b.Name==(mine?"Mine":builtInOnly?"BuiltIn":"All");
                b.Background=active?Brushes.White:Brushes.Transparent;
                b.Foreground=Color(active?"#262830":"#686B72");
                b.FontWeight=active?FontWeights.SemiBold:FontWeights.Normal;
            }
            if(!mine)workspace.Populate(this,query);
            if(!builtInOnly){
                foreach(var item in saved)AddCard(item,0,null,false,query);
                foreach(var opt in scenes)AddCard(originals[0],Array.IndexOf(SceneKeys,opt.Scene),opt,false,query);
            }
            bool empty=container.Children.Count==0;
            Panel("Empty").Visibility=empty?Visibility.Visible:Visibility.Collapsed;
            if(empty){
                Label("LibraryStatus").Text=query!="" || tagFilter!=""?"没有匹配的作品":"还没有 "+ModeName+" 个人作品";
                bool filtered=query!="" || tagFilter!="";
                Label("EmptyHint").Text=filtered?"换个名称或标签再试。":"导入作品，或从内置作品中挑一只，修改后保存到个人库。";
                Btn("EmptyAll").Content=filtered?"清除筛选":"去挑选内置作品";
            }
            if(!reveal)Get<ScrollViewer>("Shelf").ScrollToTop();
        }

        // The artwork is shared by all cards of one kind. DrawingBrush is
        // frozen so scrolling and filtering never allocate scene bitmaps.
        static class ShelfArt
        {
            static readonly Brush Meadow=Draw("#DDECE2","#F8F2D8","#A7CABB","#BAD4B4","#8CB39C",0);
            static readonly Brush Orchard=Draw("#FAE2C6","#FFF2D6","#E5AE78","#F0C888","#C68850",1);
            static readonly Brush Blossom=Draw("#F3DDDF","#FCF1E8","#DEB3BE","#E9C9CD","#BC8294",2);
            static readonly Brush Summit=Draw("#D9E5F3","#F0F4FA","#A9BED8","#C8D6E9","#8CA8CC",3);
            static readonly Brush Dusk=Draw("#C7C5E7","#F7D6C8","#9995C1","#C4ACCB","#81799F",4);
            static readonly Brush Lagoon=Draw("#DFF3EF","#A1D3DE","#7FB7C9","#99C7CA","#5299A5",5);

            internal static Brush For(string name,int mode,bool dog,bool sprite)
            {
                if(mode==1 || name=="黑炭")return Dusk;
                if(mode==2)return Lagoon;
                if(dog || name=="枫糖")return Orchard;
                if(name=="雪绒")return Blossom;
                return sprite || name=="蓝羽"?Summit:Meadow;
            }
            static void Layer(DrawingContext dc,string path,string color,double opacity)
            {
                dc.PushOpacity(opacity);
                dc.DrawGeometry(Color(color),null,Geometry.Parse(path));
                dc.Pop();
            }
            static Brush Draw(string top,string baseColor,string hill,string ground,string accent,int scene)
            {
                var group=new DrawingGroup();
                var bounds=new Rect(0,0,300,196);
                using(var dc=group.Open()){
                    var sky=new LinearGradientBrush(((SolidColorBrush)Color(top)).Color,
                        ((SolidColorBrush)Color(baseColor)).Color,90);
                    dc.DrawRectangle(sky,null,bounds);
                    if(scene==5){
                        Layer(dc,"M32,0 L85,0 L0,154 L0,79 Z M104,0 H126 L20,181 Z M200,0 H251 L121,188 Z","White",.17);
                        var bubble=new Pen(Color("#BCFFFFFF"),1.4);
                        foreach(var p in new[]{new Point(38,49),new Point(256,88),new Point(279,68),new Point(52,93)})
                            dc.DrawEllipse(null,bubble,p,5,5);
                        dc.DrawEllipse(null,bubble,new Point(48,34),2.6,2.6);
                    }else if(scene==4){
                        Layer(dc,"M225,24 A18,18 0 1 0 248,47 A19,19 0 0 1 225,24 Z M42,59 L44,65 L50,67 L44,69 L42,75 L40,69 L34,67 L40,65 Z M66,41 L67,44 L70,45 L67,46 L66,49 L65,46 L62,45 L65,44 Z","#FFF8DB",.97);
                        Layer(dc,"M110,54 L175,19 L115,55 Z M259,104 L293,86 L262,104 Z","White",.67);
                    }else{
                        dc.DrawEllipse(Color("#F7FFF6CE"),null,new Point(scene==1 || scene==3?55:245,59),24,24);
                        if(scene==1 || scene==3)dc.PushTransform(new MatrixTransform(-1,0,0,1,300,0));
                        Layer(dc,"M18,75 Q19,67 28,67 Q30,56 43,58 Q49,46 62,49 Q73,51 76,65 Q88,62 92,75 Z M220,72 Q223,66 231,67 Q235,59 243,62 Q249,55 256,64 Q268,63 271,72 Z","White",.66);
                        if(scene==1 || scene==3)dc.Pop();
                    }
                    if(scene==3){
                        Layer(dc,"M0,123 L49,89 L96,136 L135,118 L182,133 L247,85 L300,131 V196 H0 Z",hill,.72);
                        Layer(dc,"M26,105 L49,89 L67,107 L49,101 L43,106 L41,102 Z M223,103 L247,85 L266,102 L249,98 L246,105 L239,99 Z","White",.73);
                    }else{
                        Layer(dc,scene==5?"M0,152 Q65,118 148,166 T300,132 V196 H0 Z":
                            "M0,111 Q52,104 102,141 C167,185 235,89 300,115 V196 H0 Z",hill,.52);
                    }
                    Layer(dc,"M0,136 C49,128 69,153 147,148 S249,118 300,138 V196 H0 Z",ground,.9);
                    Layer(dc,"M0,155 Q60,165 137,154 T300,160 V196 H0 Z",baseColor,.33);
                    // A few foreground leaves give each real pet a place to stand.
                    Layer(dc,scene==5?"M0,196 V158 Q15,167 16,183 Q12,165 19,148 Q34,159 25,187 Q29,164 47,159 Q47,183 34,196 Z M261,196 Q274,177 262,161 Q279,169 275,190 Q282,180 275,156 Q271,142 288,135 Q281,153 292,164 Q300,184 284,196 Z":
                        "M0,181 Q12,177 28,187 Q12,176 16,163 Q33,168 35,185 Q33,166 46,164 Q48,180 37,189 Q52,177 65,183 L56,196 H0 Z M236,196 Q251,181 271,188 Q259,184 256,171 Q277,171 279,191 Q275,169 291,157 Q295,170 286,185 Q292,179 300,178 V196 Z",accent,.58);
                    if(scene!=5){
                        dc.DrawEllipse(Color("#EDFFFDF1"),null,new Point(51,176),2.5,2.5);
                        dc.DrawEllipse(Color("#DDFFFDF1"),null,new Point(272,162),2,2);
                        dc.DrawEllipse(Color("#E2FFFDF1"),null,new Point(251,175),3,3);
                        var shade=new RadialGradientBrush(((SolidColorBrush)Color("#49352C41")).Color,
                            ((SolidColorBrush)Color("#00352C41")).Color);
                        dc.DrawEllipse(shade,null,new Point(150,155),scene==4?81:65,9);
                    }
                }
                var brush=new DrawingBrush(group){ViewboxUnits=BrushMappingMode.Absolute,Viewbox=bounds,Stretch=Stretch.Fill};
                brush.Freeze();
                return brush;
            }
        }

        void AddCard(Pet item,int mode,Options preset,bool dog,string query)
        {
            bool personal=preset!=null || (!dog && mode==0 && Personal(item));
            string title=dog?"麦芽":preset!=null?preset.SceneName:mode>0?SceneTitles[mode]:item.Name;
            bool full=!dog && item.FullCat;
            bool simple=is3D && !dog && !personal && mode==0 && !full;
            bool active=!SceneSuspended && !dog && full==committed.FullCat && Same(title,SavedName) && Active3D()==is3D;
            string key=ModeName+":"+mode+":"+(personal?"custom:":"builtin:")+title;
            string[] labels=tags.Get(key);
            if(tagFilter!="" && !labels.Contains(tagFilter,StringComparer.OrdinalIgnoreCase))return;
            string description=full?"完整版 · 激光追逐、抵达动作和自由游荡":simple?"简化版 · 默认 4 项停留动作，动作更少":"";
            if((title+" "+description+" "+String.Join(" ",labels)).IndexOf(query.TrimStart('#'),StringComparison.OrdinalIgnoreCase)<0)return;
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
                    int density=personal?1:is3D?3:2;
                    portraits[key]=img=full?FullCatPortrait(density):mode>0?ScenePortrait(mode,preset,density):Stage.Portrait(item,0,0,is3D,opt.CatRig,density);
                }
            }
            string label=mode>0?"互动场景":dog?"GLB 模型":sprite?"逐帧动画":is3D?"关节动画":"实时动画";
            if(full || simple)label=full?"完整版 · 激光追逐":"简化版 · 动作更少";
            if(personal)label="个人 · "+(mode==0 && !sprite?ModeName+" 作品":label);
            var body=new Grid();
            body.RowDefinitions.Add(new RowDefinition());
            body.RowDefinitions.Add(new RowDefinition{Height=new GridLength(70)});
            var art=new Grid{ClipToBounds=true};
            body.Children.Add(new Border{Background=ShelfArt.For(title,mode,dog,sprite),CornerRadius=new CornerRadius(14,14,0,0),Child=art});
            var image=new Image{Source=img,Stretch=Stretch.Uniform,MaxHeight=mode==1?192:181,Margin=new Thickness(6,0,6,0)};
            RenderOptions.SetBitmapScalingMode(image,BitmapScalingMode.HighQuality);
            art.Children.Add(image);
            // The default pet and the active pet can differ after an upgrade.
            if(full){
                art.Children.Add(new Border{
                    HorizontalAlignment=HorizontalAlignment.Left,VerticalAlignment=VerticalAlignment.Top,
                    Margin=new Thickness(12),Padding=new Thickness(8,4,8,4),CornerRadius=new CornerRadius(7),
                    Background=Color("#EFFFFFFF"),IsHitTestVisible=false,
                    Child=new TextBlock{Text="默认桌宠",FontSize=11,FontWeight=FontWeights.SemiBold,Foreground=Color("#614633")}
                });
            }
            var info=new DockPanel{Margin=new Thickness(16,0,14,0),VerticalAlignment=VerticalAlignment.Center};
            Action open=()=>{
                if(dog)LoadDog();
                else Choose(catalog.Resolve(item),false,mode,preset);
                tagKey=key;
            };
            var details=new Grid();
            details.RowDefinitions.Add(new RowDefinition{Height=new GridLength(25)});
            details.RowDefinitions.Add(new RowDefinition{Height=new GridLength(24)});
            var heading=new DockPanel();
            details.Children.Add(heading);
            if(active){
                var status=new TextBlock{Text="使用中",FontSize=11,FontWeight=FontWeights.SemiBold,
                    Foreground=Color("#B94327"),VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(7,0,0,0)};
                DockPanel.SetDock(status,Dock.Right);heading.Children.Add(status);
            }
            heading.Children.Add(new TextBlock{Text=title,Foreground=Color("#262830"),FontSize=16,
                FontWeight=FontWeights.SemiBold,TextTrimming=TextTrimming.CharacterEllipsis,VerticalAlignment=VerticalAlignment.Center});
            var meta=new DockPanel();
            Grid.SetRow(meta,1);details.Children.Add(meta);
            meta.Children.Add(new TextBlock{Text=label,Foreground=Color("#686B72"),FontSize=12,VerticalAlignment=VerticalAlignment.Center});
            meta.Children.Add(new Border{Width=1,Height=11,Margin=new Thickness(8,0,4,0),Background=Color("#DDDBD7")});
            var tagContent=new DockPanel();
            tagContent.Children.Add(new System.Windows.Shapes.Path{Data=Geometry.Parse("M1,1 H6 L12,7 L7,12 L1,6 Z M4,3.5 A0.5,0.5 0 1 0 4,4.5 A0.5,0.5 0 1 0 4,3.5"),
                Stroke=Color("#686B72"),StrokeThickness=1.1,StrokeLineJoin=PenLineJoin.Round,Margin=new Thickness(0,0,4,0),
                VerticalAlignment=VerticalAlignment.Center});
            tagContent.Children.Add(new TextBlock{Text=labels.Length==0?"标签":labels[0]+(labels.Length>1?" +"+(labels.Length-1):""),
                TextTrimming=TextTrimming.CharacterEllipsis,VerticalAlignment=VerticalAlignment.Center});
            var tag=new Button{Content=tagContent,FontSize=12,Padding=new Thickness(4,1,4,1),Background=Brushes.Transparent,
                BorderThickness=new Thickness(0),Foreground=Color("#686B72"),HorizontalContentAlignment=HorizontalAlignment.Left,
                ToolTip=labels.Length==0?"添加本机标签":String.Join("  ",labels)};
            System.Windows.Automation.AutomationProperties.SetName(tag,"编辑「"+title+"」的标签");
            tag.Click+=(s,e)=>{e.Handled=true;Try(()=>SetLabels(key));};
            meta.Children.Add(tag);
            var preview=new Button{Content="预览",FontSize=13,FontWeight=FontWeights.SemiBold,
                Foreground=Color("#A13C23"),Background=Color("#FCE8DE"),BorderThickness=new Thickness(0),
                Padding=new Thickness(10,6,10,6),VerticalAlignment=VerticalAlignment.Center,
                ToolTip="试用后可应用到桌面"};
            System.Windows.Automation.AutomationProperties.SetName(preview,"预览「"+title+"」");
            System.Windows.Automation.AutomationProperties.SetAutomationId(preview,"PreviewPet");
            preview.Click+=(s,e)=>{e.Handled=true;Try(open);};
            DockPanel.SetDock(preview,Dock.Right);info.Children.Add(preview);
            var arrow=new Button{Content="动作",FontSize=13,Foreground=Color("#37383E"),
                Background=Brushes.Transparent,BorderThickness=new Thickness(0),Margin=new Thickness(3,0,3,0),
                Padding=new Thickness(7,6,7,6),VerticalAlignment=VerticalAlignment.Center,ToolTip="查看和编辑动作"};
            System.Windows.Automation.AutomationProperties.SetName(arrow,title+"的动作列表");
            arrow.Click+=(s,e)=>{e.Handled=true;Try(()=>{open();OpenIndex();});};
            DockPanel.SetDock(arrow,Dock.Right);info.Children.Add(arrow);
            info.Children.Add(details);
            Grid.SetRow(info,1);body.Children.Add(info);
            var button=new Button{Style=(Style)win.FindResource("Card"),Content=body,Height=266,
                BorderBrush=Color(active?"#DB876C":"#E7E6E2"),ToolTip=description!=""?description:"打开「"+title+"」"};
            var container=Get<WrapPanel>("Cards");
            System.Windows.Automation.AutomationProperties.SetName(button,title);
            System.Windows.Automation.AutomationProperties.SetAutomationId(button,preset!=null?"CustomScene"+container.Children.Count:dog?"DogCard":mode==1?"LaserCard":mode==2?"FishCard":"PetCard"+container.Children.Count);
            button.Click+=(s,e)=>{if(e.OriginalSource==button)Try(open);};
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
                // A newly imported pet may later reuse this display name.
                // Never grant it the previous pet's desktop permissions.
                var book=BehaviorBook.FileName(baseline.Name);
                if(System.IO.File.Exists(book))System.IO.File.Delete(book);
                catalog.Forget(baseline.Name);
                library.RemoveAll(p=>Same(p.Name,baseline.Name));
            }
            if(tags.Get(tagKey).Length>0)tags.Set(tagKey,"");
            ResetFilters();
            portraits.Clear();
            LibraryHome();
        }

    }
}
