using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;

namespace MouseFeat
{
    // Every panel shares this navigator and the same preview clock. Rows carry
    // stable IDs; rebuilding after a rename never changes an event or an asset.
    internal sealed partial class Studio
    {
        readonly Dictionary<string,MotionButton> railRows=new Dictionary<string,MotionButton>();
        readonly Dictionary<string,Button> railPlayers=new Dictionary<string,Button>();
        readonly HashSet<string> folded=new HashSet<string>();
        string selectedMotion="idle";
        string editingEntry;
        Options alternatePreview;
        int previewScale=100;
        bool ignoreFilter;

        internal Button MotionRow(string id){return railRows[id];}
        internal Button Player(string id){return railPlayers[id];}
        void InitializeRail()
        {
            Btn("ImportMotion").Click+=(s,e)=>Try(()=>{if(toolPage!=ToolPage.Catalog)OpenIndex();ReadMotionFile();});
            Btn("NewMotion").Click+=(s,e)=>Try(StartNewMotion);
            Get<TextBox>("ClipFilter").TextChanged+=(s,e)=>{
                if(!ignoreFilter && pet!=null && !atHome)Try(RefreshRail);
            };
            Btn("ZoomOut").Click+=(s,e)=>Zoom(previewScale-25);
            Btn("ZoomIn").Click+=(s,e)=>Zoom(previewScale+25);
            Btn("ZoomLevel").Click+=(s,e)=>Zoom(100);
            Btn("ToggleInput").Click+=(s,e)=>{
                bool interactive=!stage.Interactive;
                if(interactive && (locked || auditionPhase>0))RestartPlayback();
                if(interactive && stage.Paused){stage.TogglePause();Btn("PauseDemo").Content="暂停";}
                if(stage.Frozen)stage.Play(stage.Playing);
                SetInput(interactive);
            };
        }
        void SetInput(bool allow)
        {
            stage.Interactive=allow;
            stage.InspectStrip=toolPage==ToolPage.Catalog && !allow;
            var b=Btn("ToggleInput");
            b.Content=scene!=0?(allow?"自动演示":"鼠标接管"):(allow?"关闭互动":"开启互动");
            b.ToolTip=scene!=0?"只切换工坊试玩方式。要隐藏道具，请在「场景编辑」中选择「仅系统指针」。":
                allow?"画布正在响应鼠标，点击改为单独试播":"让画布响应移动、点击和滚轮";
            b.Background=Color(allow?"#FCE8DE":"#F8F8F6");
            b.Foreground=Color(allow?"#B94327":"#494B54");
        }
        void Zoom(int percent)
        {
            previewScale=Math.Max(75,Math.Min(175,percent));
            var transform=(ScaleTransform)win.FindName("PreviewZoom");
            transform.ScaleX=transform.ScaleY=previewScale/100.0;
            Btn("ZoomLevel").Content=previewScale+"%";
            Btn("ZoomIn").IsEnabled=previewScale<175;
            Btn("ZoomOut").IsEnabled=previewScale>75;
        }
        void ResetRail()
        {
            ignoreFilter=true;Get<TextBox>("ClipFilter").Clear();ignoreFilter=false;
            folded.Clear();folded.Add("extra");
            selectedMotion="idle";Zoom(100);SetInput(true);
            Get<ScrollViewer>("RailScroll").ScrollToTop();
        }
        void RefreshRail()
        {
            if(pet==null || atHome)return;
            var host=Panel("Actions");
            host.Children.Clear();railRows.Clear();railPlayers.Clear();
            Btn("NewMotion").Visibility=scene==0 && options.Cat3D?Visibility.Visible:Visibility.Collapsed;
            var all=CurrentIndex().Actions;
            string filter=Get<TextBox>("ClipFilter").Text.Trim();
            Label("FilterPlaceholder").Visibility=filter.Length>0?Visibility.Hidden:Visibility.Visible;
            int n=0;
            // These three gestures belong to the chase controller. Keep the
            // shortcuts searchable without adding fake clips to exported pets.
            var groups=ActionIndex.Groups.ToList();
            if(Feline)groups.Insert(groups.IndexOf("random")+1,"arrival");
            foreach(string groupKey in groups){
                string key=groupKey;
                string title=key=="arrival"?"抵达鼠标":ActionIndex.GroupNames[Array.IndexOf(ActionIndex.Groups,key)];
                var rows=key=="arrival"
                    ?ArrivalKeys.Select((id,i)=>new ActionIndex.Item{Id=id,Label=ArrivalNames[i],Group=key})
                    :all.Where(x=>x.Group==key);
                var set=rows.Where(x=>MatchesMotion(x,filter,title)).ToArray();
                if(set.Length==0 && (filter.Length>0 || key=="extra"))continue;
                n+=set.Length;
                var tray=new StackPanel();
                var header=Cmd("",()=>{},"Group_"+key);
                header.Style=(Style)win.FindResource("Flat");
                header.Padding=new Thickness(7,1,9,1);
                header.Margin=new Thickness(0,n==set.Length?1:9,0,2);
                header.HorizontalContentAlignment=HorizontalAlignment.Stretch;
                var heading=new DockPanel();
                var arrow=new System.Windows.Shapes.Path{
                    Width=10,Height=10,VerticalAlignment=VerticalAlignment.Center,
                    Stroke=MotionButton.Muted,StrokeThickness=1.4,StrokeLineJoin=PenLineJoin.Round,
                    StrokeStartLineCap=PenLineCap.Round,StrokeEndLineCap=PenLineCap.Round};
                heading.Children.Add(arrow);
                var count=Caption(set.Length.ToString(),11);
                count.Width=16;count.TextAlignment=TextAlignment.Center;
                DockTo(heading,count,Dock.Right);
                var group=Caption(title,12);group.Margin=new Thickness(7,0,0,0);
                group.FontWeight=FontWeights.SemiBold;
                heading.Children.Add(group);header.Content=heading;
                AutomationProperties.SetName(header,title);
                Action show=()=>{
                    bool visible=!folded.Contains(key) || filter.Length>0;
                    arrow.Data=visible?MotionButton.Expanded:MotionButton.Collapsed;
                    tray.Visibility=visible?Visibility.Visible:Visibility.Collapsed;
                    if(visible && tray.Children.Count==0){
                        foreach(var item in set){
                            AddMotionRow(tray,item,item.Id,ActionName(item));
                            if(item.Id=="roll" && Feline && filter.Length==0)
                                AddMotionRow(tray,item,"turnRight","右追尾");
                        }
                    }
                };
                header.Click+=(s,e)=>{
                    if(!folded.Remove(key))folded.Add(key);
                    show();HighlightMotion(selectedMotion);
                };
                host.Children.Add(header);host.Children.Add(tray);show();
            }
            if(n==0)host.Children.Add(Caption("没有匹配的动作",12));
            Label("MotionCount").Text=n.ToString();
            HighlightMotion(selectedMotion);
        }
        bool MatchesMotion(ActionIndex.Item item,string filter,string title)
        {
            return filter.Length==0 || ActionName(item).IndexOf(filter,StringComparison.OrdinalIgnoreCase)>=0 ||
                item.Id.IndexOf(filter,StringComparison.OrdinalIgnoreCase)>=0 ||
                title.IndexOf(filter,StringComparison.OrdinalIgnoreCase)>=0;
        }
        // The two commands share one highlighted surface. A small vector glyph
        // keeps playback separate and keyboard accessible at every zoom level.
        sealed class MotionButton:Button
        {
            internal static readonly Geometry Expanded=Geometry.Parse("M1 3 L5 7 L9 3");
            internal static readonly Geometry Collapsed=Geometry.Parse("M3 1 L7 5 L3 9");
            static readonly Geometry Triangle=Geometry.Parse("M1 1 L8 5 L1 9 Z");
            internal static readonly Brush Muted=Color("#686B72");
            static readonly Brush Title=Color("#32343C"), Accent=Color("#B94327"), SelectedTitle=Color("#963B22");
            static readonly Brush Hover=Color("#F8F8F6"), Warm=Color("#FCE8DE"), Quiet=Color("#94969C");
            internal readonly Border Surface=new Border{Height=32,Margin=new Thickness(0,1,0,1),CornerRadius=new CornerRadius(7)};
            readonly System.Windows.Shapes.Path triangle=new System.Windows.Shapes.Path{
                Data=Triangle,Width=10,Height=10,StrokeThickness=1.25,StrokeLineJoin=PenLineJoin.Round
            };
            bool selected;
            internal MotionButton(Button play)
            {
                var pair=new DockPanel();
                play.Content=triangle;
                DockTo(pair,play,Dock.Right);pair.Children.Add(this);
                Surface.Child=pair;
                Surface.MouseEnter+=(s,e)=>Paint();
                Surface.MouseLeave+=(s,e)=>Paint();
                Surface.IsKeyboardFocusWithinChanged+=(s,e)=>Paint();
                Paint();
            }
            internal void SelectRow(bool active)
            {
                if(selected==active)return;
                selected=active;
                Paint();
            }
            void Paint()
            {
                bool hot=Surface.IsMouseOver || Surface.IsKeyboardFocusWithin;
                Surface.Background=selected?Warm:hot?Hover:Brushes.Transparent;
                Foreground=selected?SelectedTitle:Title;
                FontWeight=selected?FontWeights.SemiBold:FontWeights.Normal;
                triangle.Stroke=hot || selected?Accent:Quiet;
                triangle.Fill=hot || selected?Accent:Brushes.Transparent;
            }
        }
        void AddMotionRow(StackPanel tray,ActionIndex.Item item,string id,string name)
        {
            var play=Cmd("",()=>ActivateRow(id,item,true),"Play_"+id);
            var open=Identify(new MotionButton(play),"Open_"+id);
            open.Click+=(s,e)=>Try(()=>ActivateRow(id,item,false));
            railRows[id]=open;railPlayers[id]=play;
            foreach(var b in new[]{open,play}){
                b.Style=(Style)win.FindResource("Flat");b.MinHeight=28;b.Padding=new Thickness(5,2,5,2);
                b.ToolTip=(b==play?"试播「":"编辑「")+name+"」";
            }
            play.Width=34;
            AutomationProperties.SetName(play,"试播 "+name);
            AutomationProperties.SetName(open,"编辑 "+name);
            open.HorizontalContentAlignment=HorizontalAlignment.Left;
            open.Padding=new Thickness(24,0,0,0);
            open.Content=new TextBlock{Text=name,FontSize=13,TextTrimming=TextTrimming.CharacterEllipsis};
            tray.Children.Add(open.Surface);
        }
        void HighlightMotion(string id)
        {
            MotionButton row;
            if(selectedMotion!=id && railRows.TryGetValue(selectedMotion,out row))row.SelectRow(false);
            selectedMotion=id??"";
            if(railRows.TryGetValue(selectedMotion,out row)){
                row.SelectRow(true);
                Label("NowPlaying").Text=((TextBlock)row.Content).Text;
            }
        }
        void RevealMotion(ActionIndex.Item item)
        {
            string query=Get<TextBox>("ClipFilter").Text.Trim();
            if(query!="" && !MatchesMotion(item,query,ActionIndex.GroupNames[Array.IndexOf(ActionIndex.Groups,item.Group)])){
                ignoreFilter=true;Get<TextBox>("ClipFilter").Clear();ignoreFilter=false;
            }
            folded.Remove(item.Group);
            RefreshRail();
            HighlightMotion(item.Id);
            if(railRows.ContainsKey(item.Id)){
                Panel("Actions").UpdateLayout();
                railRows[item.Id].BringIntoView();
            }
        }
        void ActivateRow(string id,ActionIndex.Item item,bool previewOnly)
        {
            if(item.Group=="arrival"){
                SelectActivity(true,ArrivalIds[Array.IndexOf(ArrivalKeys,id)]);
                return;
            }
            if(toolPage==ToolPage.Templates && item.Slot>=0 && item.Slot<Motions.Length && id!="turnRight"){
                TestClip(item.Slot);
                if(!previewOnly)SetInput(false);
                return;
            }
            if(Rig!=null && item.Slot>=0 && id!="turnRight"){
                SetInput(false);
                if(editingEntry!=null)CloseRig();
                OpenJointAction(item.Id);
                if(previewOnly && locked)RestartPlayback();
                return;
            }
            if(!previewOnly || item.Source || item.Custom || toolPage==ToolPage.Catalog ||
                toolPage==ToolPage.Assistant || toolPage==ToolPage.Mesh)InspectAction(item);
            else Play(item.PlayId);
            if(id=="turnRight")Play(21);
            SetInput(false);
        }
        void OpenIndex()
        {
            var active=CurrentIndex().Actions.FirstOrDefault(a=>a.Id==(selectedMotion=="turnRight"?"roll":selectedMotion))??CurrentIndex().Actions.First();
            InspectAction(active);
            RevealMotion(active);
        }
    }
}
