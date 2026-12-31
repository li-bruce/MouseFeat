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
            if(item.FullCat)return true;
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
            SetupHome();
            Btn("CompanionTab").Click+=(s,e)=>Try(OpenCompanion);
            Btn("SwitchStudio").Click+=(s,e)=>Try(()=>ChangeWorkspace(!is3D,landing));
            Btn("EmptyAll").Click+=(s,e)=>{
                bool first=mine && tagFilter=="" && Get<TextBox>("Search").Text.Trim()=="";
                resettingHub=true;
                try{ResetFilters();builtInOnly=first;}
                finally{resettingHub=false;}
                Cards(false);
            };
            Btn("ClearSearch").Click+=(s,e)=>Get<TextBox>("Search").Clear();
            Get<TextBox>("Search").TextChanged+=(s,e)=>{
                bool filled=Get<TextBox>("Search").Text.Length>0;
                Label("SearchHint").Visibility=filled?Visibility.Collapsed:Visibility.Visible;
                Btn("ClearSearch").Visibility=filled?Visibility.Visible:Visibility.Collapsed;
                if(AtHome && landing==Hub.Library && !resettingHub)Cards(false);
            };
            Btn("ExampleCard").Click+=(s,e)=>Try(OpenExample);
            Btn("GuideDog").Click+=(s,e)=>Try(LoadDog);
            Btn("GuideKit").Click+=(s,e)=>Try(ExportKit);
            Btn("Guide").Click+=(s,e)=>Try(()=>workspace.Guide(this));
            Btn("Kit").Click+=(s,e)=>Try(ExportKit);
            win.PreviewKeyDown+=(s,e)=>{
                if(e.Key==System.Windows.Input.Key.Escape && (!AtHome || landing!=Hub.Start) &&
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
        // GetField (e.g. a weight edit) may change reflection enumeration order.
        // A reordered JSON object must never prompt the user to discard a clean copy.
        static readonly System.Reflection.FieldInfo[] optionFields=typeof(Options).GetFields()
            .OrderBy(f=>f.Name,StringComparer.Ordinal).ToArray();
        static string Fingerprint(Options value)
        {
            return new JavaScriptSerializer().Serialize(optionFields.Select(f=>f.GetValue(value)).ToArray());
        }
        bool CanLeave()
        {
            if(atHome || pet==null)return true;
            bool changed=dirty || (!sampleCard && imported) || !Same(pet.Name,baseline.Name) ||
                Fingerprint(toolPage==ToolPage.Templates?sampleOptions:options)!=originalControls ||
                (scene!=0 && Get<TextBox>("SceneName").Text.Trim()!=originalSceneName) ||
                (toolPage==ToolPage.Templates && Get<TextBox>("ProjectName").Text.Trim()!=initialProjectName);
            return !changed || Confirm("「"+(scene==0?pet.Name:SceneTitle)+"」有未保存的修改。要放弃修改并离开吗？");
        }
        void Back()
        {
            if(InSettings){if(atHome)ShowHub(landing);else Page(false);return;}
            if(atHome){ShowHub(Hub.Start);return;}
            if(CanLeave())ReturnToHub(landing);
        }
        internal void OpenWorkspace(bool use3D){ChangeWorkspace(use3D,Hub.Start);}
        void ChangeWorkspace(bool use3D,Hub destination)
        {
            if(!CanLeave())return;
            // Close previews using their own workspace before replacing it.
            CloseTools();CloseRig();
            is3D=use3D;
            resettingHub=true;
            try{ResetFilters();}
            finally{resettingHub=false;}
            Get<WrapPanel>("Cards").Children.Clear();
            ReturnToHub(destination);
            Get<ScrollViewer>("Shelf").ScrollToTop();
        }
        void LibraryHome(){ReturnToHub(Hub.Library);}
        void ReturnToHub(Hub destination)
        {
            CloseTools();
            CloseRig();
            atHome=true;
            stage.Clear();
            Panel("Actions").Children.Clear();
            railRows.Clear();railPlayers.Clear();index=null;
            pet=baseline=samplePet=null;
            dirty=imported=sampleCard=false;
            ConfigureWorkspace();
            ShowHub(destination);
        }
        void ConfigureWorkspace()
        {
            win.Title="MouseFeat · "+ModeName+" 桌宠工坊   v0.15.0";
            Label("WorkspaceTitle").Text=ModeName+" 工坊";
            Btn("SwitchStudio").ToolTip="切换到 "+(is3D?"2D":"3D")+" 工坊";
            Label("ImportTitle").Text=workspace.ImportTitle;
            Label("ExampleTitle").Text=workspace.ExampleTitle;
            Label("ExampleCaption").Text=workspace.ExampleCaption;
            Label("GuideTitle").Text=workspace.GuideTitle;
            Label("GuideCaption").Text=workspace.GuideCaption;
            Label("KitTitle").Text="导出 "+ModeName+" 模板";
            Btn("Kit").ToolTip=workspace.KitCaption;

            Btn("ImportButton").ToolTip=workspace.ImportHint;
        }
        void Page(bool settings)
        {
            Get<Grid>("ModelGuide").Visibility=Visibility.Collapsed;
            InSettings=settings;
            bool top=atHome && !settings;
            Panel("LibraryNav").Visibility=atHome?Visibility.Visible:Visibility.Collapsed;
            Panel("Navigation").Visibility=!atHome?Visibility.Visible:Visibility.Collapsed;
            foreach(var tab in Panel("Navigation").Children.OfType<Button>())tab.IsEnabled=!settings;
            for(int i=0;i<hubPages.Length;i++){
                Get<Grid>(hubPages[i]).Visibility=top && (int)landing==i?Visibility.Visible:Visibility.Collapsed;
                SelectSection(Btn(hubLinks[i]),top && (int)landing==i);
            }
            Get<Grid>("Subpage").Visibility=top?Visibility.Collapsed:Visibility.Visible;
            Get<Grid>("CasePage").Visibility=settings || atHome?Visibility.Collapsed:Visibility.Visible;
            Panel("CaseCommands").Visibility=settings?Visibility.Collapsed:Visibility.Visible;
            Get<ContentControl>("SettingsHost").Visibility=settings?Visibility.Visible:Visibility.Collapsed;
            Btn("SwitchStudio").Visibility=atHome?Visibility.Visible:Visibility.Collapsed;
            SelectSection(Btn("Interactions"),settings);
            Btn("Interactions").IsEnabled=!settings;
            Btn("AiSettings").Visibility=settings?Visibility.Visible:Visibility.Collapsed;
            Label("LibraryLink").Text=settings && !atHome?"返回作品":
                landing==Hub.Library && mine?"个人库":hubTitles[(int)landing];
            Label("PageTitle").Text=settings?"全局设置":pet==null?"":scene==0?pet.Name:SceneTitle;
            RefreshClock();
        }

        void Section(string key)
        {
            stage.ShowQuietZone=key=="FollowTab" && Get<CheckBox>("ShowQuietZone").IsChecked==true;
            foreach(Button tab in Panel("Navigation").Children.OfType<Button>()){
                SelectSection(tab,tab.Name==key);
            }
            Label("SectionName").Text=Btn(key).Content.ToString();
            Get<ScrollViewer>("EditorScroll").ScrollToTop();
        }
        void ConfigureTools()
        {
            bool demo=scene!=0;
            Btn("CompanionTab").Visibility=is3D && !demo && Feline?Visibility.Visible:Visibility.Collapsed;
            Btn("SaveCurrentScene").Visibility=demo?Visibility.Visible:Visibility.Collapsed;
            Btn("SkinTab").Visibility=pet.IsMesh?Visibility.Collapsed:Visibility.Visible;
            Btn("RigTab").Visibility=is3D?Visibility.Visible:Visibility.Collapsed;
            Btn("RigTab").Content=pet.IsMesh?"动作映射":"关节动画";
            Btn("TemplateTab").Visibility=demo?Visibility.Collapsed:Visibility.Visible;
            Btn("RuleTab").Visibility=scene==2?Visibility.Collapsed:Visibility.Visible;
            Btn("SkinTab").Content=demo?"场景编辑":CustomPicture(pet)?"素材详情":"外观设计";
            Btn("PaintCoat").Visibility=!demo && Feline?Visibility.Visible:Visibility.Collapsed;
            Btn("AssistantTab").Visibility=demo?Visibility.Collapsed:Visibility.Visible;
        }
    }
}
