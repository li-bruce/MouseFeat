using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // Library -> one case -> that case's tools. Global preferences are a
    // separate view on top of the current location, never a new selection.
    internal sealed partial class Studio
    {
        // Workspaces supply their own cards, file picker, examples and guides.
        // The shell owns the navigation stack and a single playback surface.
        abstract class Workspace
        {
            internal string Name,Accent,Tint,ImportTitle,ImportHint,Filter;
            internal string ExampleTitle,ExampleCaption,GuideTitle,GuideCaption,KitCaption;
            internal abstract int Count(Studio owner);
            internal abstract void Populate(Studio owner,string query);
            internal abstract Pet Example(Studio owner,Options opt);
            internal abstract void Guide(Studio owner);
        }

        static readonly Workspace Frames=new FramesWorkspace(), Models=new ModelsWorkspace();
        Workspace workspace=Frames;
        bool is3D {get {return workspace==Models;} set {workspace=value?Models:Frames;}}
        bool atHome=true, sampleCard;
        string originalControls, originalSceneName;
        internal bool Is3D { get {return is3D;} }
        internal bool AtHome {get {return atHome && !InSettings;}}
        string ModeName {get {return workspace.Name;}}
        bool Model(Pet item)
        {
            System.Windows.Media.Imaging.BitmapSource image;
            bool model,sprite;
            return catalog.Thumbnail(item,out image,out model,out sprite)?model:
                item.IsMesh || ProjectProfile.IsModel(item);
        }
        bool Active3D()
        {
            if(committed.Scene!="")return committed.Scene=="laser" && committed.Cat3D;
            var value=library.FirstOrDefault(x=>Same(x.Name,committed.Selected));
            return committed.Cat3D || (value!=null && Model(value));
        }

        void SetupNavigation(bool? initialWorkspace)
        {
            var cards=Get<WrapPanel>("Cards");
            cards.SizeChanged+=(s,e)=>{
                if(e.WidthChanged && e.NewSize.Width>0)cards.ItemWidth=Math.Floor(e.NewSize.Width/3);
            };
            Btn("SwitchStudio").Click+=(s,e)=>Try(()=>OpenWorkspace(!is3D));
            Btn("EmptyAll").Click+=(s,e)=>{mine=false;Get<TextBox>("Search").Clear();Cards(false);};
            Btn("ClearSearch").Click+=(s,e)=>Get<TextBox>("Search").Clear();
            Get<TextBox>("Search").TextChanged+=(s,e)=>{
                bool filled=Get<TextBox>("Search").Text.Length>0;
                Label("SearchHint").Visibility=filled?Visibility.Collapsed:Visibility.Visible;
                Btn("ClearSearch").Visibility=filled?Visibility.Visible:Visibility.Collapsed;
                if(atHome)Cards(false);
            };
            Btn("ExampleCard").Click+=(s,e)=>Try(OpenExample);
            Btn("GuideDog").Click+=(s,e)=>Try(LoadDog);
            Btn("GuideKit").Click+=(s,e)=>Try(ExportKit);
            Btn("Guide").Click+=(s,e)=>Try(()=>workspace.Guide(this));
            Btn("Kit").Click+=(s,e)=>Try(ExportKit);
            win.PreviewKeyDown+=(s,e)=>{
                if(e.Key==System.Windows.Input.Key.Escape && !AtHome &&
                   !(e.OriginalSource is ComboBox && ((ComboBox)e.OriginalSource).IsDropDownOpen)){
                    Back();e.Handled=true;
                }
            };
            win.Closing+=(s,e)=>{
                if(shuttingDown)return;
                e.Cancel=true;
                if(!CanLeave())return;
                if(Settings.HasChanges && !Confirm("全局设置还没有保存。要放弃这些更改并关闭工坊吗？"))return;
                win.Hide();
            };
            win.IsVisibleChanged+=(s,e)=>RefreshClock();
            win.StateChanged+=(s,e)=>RefreshClock();
            OpenWorkspace(initialWorkspace??Active3D());
        }
        void RefreshClock()
        {
            CompositionTarget.Rendering-=Render;
            if(win.IsVisible && !atHome && !InSettings && win.WindowState!=WindowState.Minimized)
                CompositionTarget.Rendering+=Render;
        }
        bool Confirm(string question)
        {
            if(!win.IsLoaded)throw new InvalidOperationException(question);
            return MessageBox.Show(win,question,"MouseFeat",MessageBoxButton.YesNo,MessageBoxImage.Question,
                MessageBoxResult.No)==MessageBoxResult.Yes;
        }
        static string Fingerprint(Options value){return new JavaScriptSerializer().Serialize(value);}
        bool CanLeave()
        {
            if(atHome || pet==null)return true;
            bool changed=dirty || (!sampleCard && imported) || !Same(pet.Name,baseline.Name) ||
                Fingerprint(PreviewOptions)!=originalControls ||
                (scene!=0 && Get<TextBox>("SceneName").Text.Trim()!=originalSceneName) ||
                (toolPage==ToolPage.Templates && Get<TextBox>("ProjectName").Text.Trim()!=initialProjectName);
            return !changed || Confirm("「"+(scene==0?pet.Name:SceneTitle)+"」有未保存的修改。要放弃修改并离开吗？");
        }
        void Back()
        {
            if(InSettings){Page(false);return;}
            if(CanLeave())LibraryHome();
        }
        internal void OpenWorkspace(bool use3D)
        {
            if(!CanLeave())return;
            is3D=use3D;
            mine=false;
            Get<TextBox>("Search").Clear();
            LibraryHome();
            Get<ScrollViewer>("Shelf").ScrollToTop();
        }
        void LibraryHome()
        {
            CloseTools();
            CloseRig();
            atHome=true;
            Page(false);
            stage.Clear();
            pet=baseline=null;
            samplePet=null;
            dirty=imported=sampleCard=false;
            ConfigureWorkspace();
            Cards();
        }
        void ConfigureWorkspace()
        {
            win.Title="MouseFeat · "+ModeName+" 桌宠工坊   v0.11.1";
            Label("WorkspaceTitle").Text=ModeName+" 工坊";
            Label("SwitchTitle").Text="切换到 "+(is3D?"2D":"3D")+" 工坊";
            Label("ImportTitle").Text=workspace.ImportTitle;
            Label("ExampleTitle").Text=workspace.ExampleTitle;
            Label("ExampleCaption").Text=workspace.ExampleCaption;
            Label("GuideTitle").Text=workspace.GuideTitle;
            Label("GuideCaption").Text=workspace.GuideCaption;
            Label("KitTitle").Text="导出 "+ModeName+" 模板";
            Label("KitCaption").Text=workspace.KitCaption;
            Get<Border>("Mark").Background=Color(workspace.Accent);
            Get<Border>("ModeBadge").Background=Color(workspace.Tint);
            Label("WorkspaceTitle").Foreground=Color(workspace.Accent);
            Btn("ImportButton").ToolTip=workspace.ImportHint;
        }
        void Page(bool settings)
        {
            Get<Grid>("ModelGuide").Visibility=Visibility.Collapsed;
            InSettings=settings;
            Get<Grid>("Home").Visibility=AtHome?Visibility.Visible:Visibility.Collapsed;
            Get<Grid>("Subpage").Visibility=AtHome?Visibility.Collapsed:Visibility.Visible;
            Get<Grid>("CasePage").Visibility=settings || atHome?Visibility.Collapsed:Visibility.Visible;
            Get<StackPanel>("CaseCommands").Visibility=settings?Visibility.Collapsed:Visibility.Visible;
            Get<ContentControl>("SettingsHost").Visibility=settings?Visibility.Visible:Visibility.Collapsed;
            Btn("SwitchStudio").Visibility=AtHome?Visibility.Visible:Visibility.Collapsed;
            Btn("Interactions").Visibility=settings?Visibility.Collapsed:Visibility.Visible;
            Label("LibraryLink").Text=settings && !atHome?"返回作品":ModeName+" 桌宠库";
            Label("PageTitle").Text=settings?"全局设置":pet==null?"":scene==0?pet.Name:SceneTitle;
            RefreshClock();
        }

        void Section(string key)
        {
            foreach(Button tab in Panel("Navigation").Children.OfType<Button>()){
                bool selected=tab.Name==key;
                tab.Background=Color(selected?"#DDEFE7":"Transparent");
                tab.Foreground=Color(selected?"#13644F":"#465D56");
            }
            Label("SectionName").Text=Btn(key).Content.ToString();
            Get<ScrollViewer>("EditorScroll").ScrollToTop();
        }
        void ConfigureTools()
        {
            bool demo=scene!=0;
            Btn("SkinTab").Visibility=pet.IsMesh?Visibility.Collapsed:Visibility.Visible;
            Btn("RigTab").Visibility=is3D?Visibility.Visible:Visibility.Collapsed;
            Btn("RigTab").Content=pet.IsMesh?"动作映射":"关节动画";
            Btn("TemplateTab").Visibility=demo?Visibility.Collapsed:Visibility.Visible;
            Btn("RuleTab").Visibility=scene==2?Visibility.Collapsed:Visibility.Visible;
            Btn("SkinTab").Content=demo?"场景编辑":is3D?"猫咪配色":CustomPicture(pet)?"素材详情":"造型编辑";
        }
    }
}
