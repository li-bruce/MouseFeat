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
        void Cards(bool reveal=true)
        {
            var container=Get<WrapPanel>("Cards");
            var shelf=Get<ScrollViewer>("Shelf");
            container.Children.Clear();
            int count=library.Count-originals.Length+presets.Count;
            Btn("All").Content="全部  "+(library.Count+2+presets.Count);
            Btn("Mine").Content="个人库  "+count;
            Pick(Btn("All"),!mine);Pick(Btn("Mine"),mine);
            Label("LibraryStatus").Text=mine && count==0?"尚无自制内容":"";
            int selected=-1;
            Action<Pet,int,Options> add=(item,mode,preset)=>{
                bool custom=preset!=null || (mode==0 && Personal(item));
                string title=preset!=null?preset.SceneName:mode>0?SceneTitles[mode]:item.Name;
                bool chosen=!imported && scene==mode && (mode==0?Same(item.Name,baseline.Name):Same(title,SceneTitle));
                string key=mode+":"+title;
                int prop=preset==null?0:Array.IndexOf(Props,preset.ScenePointer)+1;
                BitmapSource img;
                bool model,sprite;
                if(!catalog.Thumbnail(item,out img,out model,out sprite)){
                    sprite=Sprite(item);
                    model=mode==0 && custom && (item.IsMesh || ProjectProfile.IsModel(item));
                    if(!portraits.TryGetValue(key,out img)){
                        var card=preset??new Options();
                        if(model) ProjectProfile.Read(item,card);
                        portraits[key]=img=Stage.Portrait(item,mode,prop,card.Cat3D,card.CatRig);
                    }
                }
                var content=new StackPanel{Orientation=Orientation.Horizontal,Width=144};
                content.Children.Add(new Image{Source=img,Width=69,Height=56});
                var caption=new StackPanel{VerticalAlignment=VerticalAlignment.Center,Width=73,Margin=new Thickness(2,0,0,0)};
                caption.Children.Add(new TextBlock{Text=title,FontSize=13,TextTrimming=TextTrimming.CharacterEllipsis,
                    FontWeight=chosen?FontWeights.Bold:FontWeights.SemiBold});
                caption.Children.Add(new TextBlock{Text=preset!=null?(preset.Cat3D?"3D 场景":"自制场景"):mode>0?"互动场景":model?"3D 作品":sprite?"逐帧动画":custom?"自制":"实时动画",
                    FontSize=11,Foreground=Color("#58746C"),Margin=new Thickness(0,4,0,0)});
                content.Children.Add(caption);
                var button=new Button{Content=content,Width=151,Height=78,Padding=new Thickness(0),
                    Margin=new Thickness(0,0,3,7),ToolTip=title,BorderThickness=new Thickness(chosen?2:1),
                    BorderBrush=Color(chosen?"#247B67":"#DCE4DE"),
                    Background=Color(chosen?"#E7F6EE":mode==1?"#FFF3EE":mode==2?"#E9F5F5":"#FFFFFF")};
                System.Windows.Automation.AutomationProperties.SetName(button,title);
                System.Windows.Automation.AutomationProperties.SetAutomationId(button,preset!=null?"CustomScene"+container.Children.Count:mode==1?"LaserCard":mode==2?"FishCard":"PetCard"+container.Children.Count);
                if(chosen)selected=container.Children.Count;
                button.Click+=(s,e)=>Try(()=>{
                    if(!CanReplaceMesh())return;
                    Choose(catalog.Resolve(item),false,mode,preset);
                    Note(mode==0?"预览中，点击「应用到桌面」切换。":"正在工坊内试玩。应用到桌面后，下次启动也会使用此场景。");
                });
                container.Children.Add(button);
            };
            if(!mine){
                foreach(var item in originals)add(item,0,null);
                add(originals[0],1,null);add(originals[0],2,null);
            }
            foreach(var item in library.Skip(originals.Length))add(item,0,null);
            foreach(var saved in presets)add(originals[0],Array.IndexOf(SceneKeys,saved.Scene),saved);
            if(!reveal)shelf.ScrollToTop();
            else if(selected>=0){
                double y=selected/3*85;
                if(y<shelf.VerticalOffset)shelf.ScrollToVerticalOffset(y);
                else if(y+78>shelf.VerticalOffset+170)shelf.ScrollToVerticalOffset(Math.Max(0,y-85));
            }
        }
        internal void RemovePersonal()
        {
            if(scene!=0){
                string name=options.SceneName;
                if(String.IsNullOrEmpty(name))throw new InvalidOperationException("内置场景不能移除。");
                if(Same(name,committed.SceneName))throw new InvalidOperationException("这个场景正在使用。请先应用另一张卡片。");
                LocalScenes.Remove(name);
                presets.RemoveAll(p=>Same(p.SceneName,name));
                portraits.Remove(scene+":"+name);
            } else {
                if(imported || !Personal(baseline))throw new InvalidOperationException("只能移除已保存的自制桌宠。");
                if(Same(baseline.Name,committed.Selected))throw new InvalidOperationException("这只桌宠仍在使用中。请先应用另一只普通桌宠。");
                Packs.Remove(baseline);
                catalog.Forget(baseline.Name);
                library.RemoveAll(p=>Same(p.Name,baseline.Name));
                portraits.Remove("0:"+baseline.Name);
            }
            mine=false;
            RestoreSelection();
            Note("已从本地库移除。");
        }

    }
}
