using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using Microsoft.Win32;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        // Keep just one native preview running. Cross-workspace commands are
        // dispatched only after the modal editor has released its resources.
        internal void OpenCompanion()
        {
            if(atHome || !is3D || scene!=0 || pet==null || pet.IsMesh || CustomPicture(pet))return;
            CompositionTarget.Rendering-=Render;
            try {
                using(var hub=new CompanionWorkspace(win,pet,options,LoadBehaviorBook(),ApplyBehaviorBook,Settings.SavedPointer)){
                    hub.Page.ShowDialog();
                    switch(hub.Target){
                        case "pointer": Page(true);Settings.ShowPointer();break;
                        case "joint": OpenJointAction(hub.SelectedClip);break;
                        case "assistant": OpenAssistantFor(hub.SelectedClip);break;
                    }
                }
            } finally {RefreshClock();}
        }

        internal sealed partial class CompanionWorkspace : IDisposable
        {
            internal readonly Window Page;
            internal string Target {get;private set;}
            internal string SelectedClip {get;private set;}
            BehaviorBook book;
            readonly Action<BehaviorBook> apply;
            readonly CompanionStage stage;
            readonly Dictionary<string,string> titles=new Dictionary<string,string>();
            readonly Dictionary<string,Button> clips=new Dictionary<string,Button>();
            readonly Dictionary<string,Button> pointers=new Dictionary<string,Button>();
            static readonly string[] Tabs={"Train","Prop","Clip","Rule"};
            static readonly string[] Headings={"手势试演","道具库","动画片段","行为编排"};
            static readonly string[] Modes={"companion","interact","train"};
            static readonly string[] ModeNames={"Companion","Interact","Train"};
            static readonly string[] ModeHints={
                "陪伴  ·  桌面点击穿透，保留原有跟随。点右侧事件可试演。",
                "互动  ·  轻点或抚摸头背。Esc 暂停，重启后从托盘恢复。",
                "训练  ·  仅在这里试验手势和行为，桌面保持陪伴模式。"
            };
            static readonly Brush Selected=Color("#FFF0E9"),Accent=Color("#A3371D"),
                Outline=Color("#E7E6E2"),Ink=Color("#262830"),Muted=Color("#686B72");
            bool dirty,loading;

            T Find<T>(string name) where T:class {return (T)Page.FindName(name);}
            Button Btn(string name){return Find<Button>(name);}
            TextBlock Label(string name){return Find<TextBlock>(name);}
            void Bind(string name,Action action){Btn(name).Click+=(s,e)=>action();}
            static void Select(Button b,bool selected)
            {
                b.Background=selected?Selected:Brushes.White;
                b.Foreground=selected?Accent:Ink;
                b.BorderBrush=selected?Color("#E6B39F"):Outline;
                b.FontWeight=selected?FontWeights.SemiBold:FontWeights.Normal;
            }
            static Button Command(string id,string text,Action action)
            {
                var b=Identify(new Button{Content=text,Padding=new Thickness(8,5,8,5),MinHeight=30},id);
                b.Click+=(s,e)=>action();
                return b;
            }

            internal CompanionWorkspace(Window owner,Pet pet,Options options,BehaviorBook draft,Action<BehaviorBook> save,string globalPointer)
            {
                draft.Validate();
                book=draft;apply=save;
                Page=(Window)LoadPanel("Companion.xaml");
                if(owner!=null){
                    if(owner.IsLoaded)Page.Owner=owner;
                    Page.Resources.MergedDictionaries.Add(owner.Resources);
                }
                Page.Width=Math.Min(Page.Width,SystemParameters.WorkArea.Width-12);
                Page.Height=Math.Min(Page.Height,SystemParameters.WorkArea.Height-12);
                Label("PetName").Text=pet.Name+"  /  3D";
                Label("PetName").ToolTip=pet.Name;
                foreach(var item in ActionIndex.Open(pet,true,null).Actions.Where(x=>x.Slot>=0)){
                    int i=item.Slot;
                    titles[item.Id]=!String.IsNullOrWhiteSpace(item.Label)?item.Label:
                        i<8?CatTitles[i]:i<15?ClipTitles[i]:ActionIndex.FelineTitles[i-15];
                }
                titles["wait"]="等待";
                foreach(var gesture in BehaviorBook.Gestures)titles[gesture.Key]=gesture.Title;
                stage=new CompanionStage(Page,pet,options,Title,trigger=>Fire(trigger),globalPointer);
                try {
                    for(int i=0;i<Tabs.Length;i++){
                        int page=i;
                        Bind(Tabs[i]+"Tab",()=>Tab(page));
                    }
                    for(int i=0;i<Modes.Length;i++){
                        string mode=Modes[i];
                        Bind(ModeNames[i],()=>SetMode(mode));
                    }
                    var icons=Find<CheckBox>("Icons");
                    icons.IsChecked=book.IconPlay;
                    icons.Click+=(s,e)=>{book.IconPlay=icons.IsChecked==true;Changed();};
                    Bind("HideDemo",stage.ShowFolder);
                    InitializeProps();
                    InitializeClips();
                    InitializeRules();
                    SetMode(book.Mode);
                    Tab(0);
                    Bind("ApplyBook",()=>Save());
                    Bind("ImportBook",()=>Exchange(true));
                    Bind("ExportBook",()=>Exchange(false));
                    Page.PreviewKeyDown+=(s,e)=>{
                        if(e.Key==Key.S && Keyboard.Modifiers==ModifierKeys.Control){e.Handled=true;Save();}
                        else if(e.Key==Key.Escape && !(Keyboard.FocusedElement is ComboBox)){
                            e.Handled=true;Page.Close();
                        }
                    };
                    Page.Closing+=(s,e)=>{
                        if(!dirty)return;
                        var confirm=MessageBox.Show(Page,"要先保存这只猫的互动配置并应用到桌面吗？\n选择“否”会放弃本次未保存的更改。","互动工坊",
                            MessageBoxButton.YesNoCancel,MessageBoxImage.Question,MessageBoxResult.Cancel);
                        e.Cancel=confirm==MessageBoxResult.Cancel || (confirm==MessageBoxResult.Yes && !Save());
                        if(e.Cancel)Target=null;
                    };
                } catch {stage.Dispose();throw;}
            }

            string Title(string action){return titles[action];}
            void Exchange(bool read)
            {
                try {
                    const string filter="互动预设|*.behavior.json";
                    if(!read){
                        var save=new SaveFileDialog{Title="导出互动预设",Filter=filter,FileName="my-cat.behavior.json",DefaultExt=".behavior.json"};
                        if(save.ShowDialog(Page)==true){
                            book.ExportFile(save.FileName);
                            stage.Explain("互动预设已导出，包括动作描述、事件、两条分支和道具选择。");
                        }
                        return;
                    }
                    var open=new OpenFileDialog{Title="导入互动预设",Filter=filter};
                    if(open.ShowDialog(Page)!=true)return;
                    var draft=BehaviorBook.ReadFile(open.FileName);
                    if(dirty && MessageBox.Show(Page,"要用导入的预设替换未保存的互动配置吗？","互动工坊",
                        MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)!=MessageBoxResult.Yes)return;
                    book=draft;
                    rule=Rule(BehaviorBook.Triggers[0]);
                    branchB=false;
                    Find<CheckBox>("Icons").IsChecked=book.IconPlay;
                    SetMode(book.Mode);
                    Tab(0);
                    Changed();
                    stage.Explain("已导入并切回陪伴，已关闭图标捉迷藏。检查后点「保存并应用」才会更新桌面。");
                } catch(Exception error){
                    MessageBox.Show(Page,error.Message,read?"无法导入互动预设":"无法导出互动预设",MessageBoxButton.OK,MessageBoxImage.Warning);
                }
            }
            public void Dispose(){stage.Dispose();}
            void Leave(string target){Target=target;Page.Close();}
            void Changed()
            {
                dirty=true;
                Label("Changes").Text="尚未保存";
                Label("Changes").Foreground=Accent;
            }
            bool Save()
            {
                try {
                    book.Validate();
                    apply(book);
                    dirty=false;
                    Label("Changes").Text="已应用";
                    Label("Changes").Foreground=Muted;
                    return true;
                } catch(Exception error){
                    MessageBox.Show(Page,error.Message,"未能保存互动配置",MessageBoxButton.OK,MessageBoxImage.Warning);
                    return false;
                }
            }
            void SetMode(string mode)
            {
                if(mode!=book.Mode){book.Mode=mode;Changed();}
                for(int i=0;i<Modes.Length;i++)Select(Btn(ModeNames[i]),mode==Modes[i]);
                Label("ModeHint").Text=ModeHints[Array.IndexOf(Modes,mode)];
                stage.Mode=mode;
                if(Find<StackPanel>("RuleShelf").Visibility==Visibility.Visible)UpdateBranch();
            }
            void Tab(int id)
            {
                for(int i=0;i<Tabs.Length;i++){
                    Select(Btn(Tabs[i]+"Tab"),id==i);
                    Find<StackPanel>(Tabs[i]+"Shelf").Visibility=id==i?Visibility.Visible:Visibility.Collapsed;
                }
                Label("Shelf").Text=Headings[id];
                Label("Count").Text=id==0?"仅试演 · 不训练参数":id==1?"指针与玩具":
                    id==2?clips.Count+" 个原生片段":book.Rules.Count+" 个事件";
                Find<ScrollViewer>("ShelfScroll").ScrollToHome();
                stage.Reset(id==0);
                switch(id){
                    case 0: ShowTests();break;
                    case 1: ShowPointer(book.Pointer);break;
                    case 2: ShowClip(SelectedClip);break;
                    case 3: ShowRule();break;
                }
                stage.FirstFrame();
            }

            void InitializeProps()
            {
                var rows=Find<StackPanel>("Pointers");
                string[] names={"跟随全局","激光点","逗猫棒","仅系统指针"};
                string[] values={"global","laser","wand","none"};
                string[] hints={"含自定义 PNG","红色光点","彩色羽穗","关闭叠加物"};
                for(int i=0;i<values.Length;i++){
                    string id=values[i];
                    var b=Command("Pointer_"+id,"",()=>ShowPointer(id));
                    var row=new DockPanel();
                    DockTo(row,Caption(hints[i],12),Dock.Right);
                    var title=Caption(names[i],14,true);
                    title.Margin=new Thickness(0,0,8,0);
                    row.Children.Add(title);
                    b.Content=row;
                    b.HorizontalContentAlignment=HorizontalAlignment.Stretch;
                    b.Padding=new Thickness(13,12,13,12);
                    b.Margin=new Thickness(0,0,0,7);
                    rows.Children.Add(b);pointers.Add(id,b);
                }
                Bind("PointerSettings",()=>Leave("pointer"));
                Bind("Ball",()=>stage.Solo("ball","场内玩具","小球随玩球片段出现。可在行为库把这段动画加到事件中。"));
            }
            void ShowPointer(string id)
            {
                if(book.Pointer!=id){book.Pointer=id;Changed();}
                foreach(var pair in pointers)Select(pair.Value,pair.Key==id);
                stage.Pointer(id);
            }

            // Descriptions remain local metadata. Nothing is forwarded to
            // a language model by browsing or playing the library.
            static readonly string[] Descriptions={
                "原地呼吸，尾梢轻摆。","短步交替，保持轻巧的步幅。","身体舒展，前后爪大幅交替。",
                "身体微微后缩，向前试探伸爪。","低下身跟住拖动的目标。","绕着尾巴快速转一圈。",
                "轻晃脑袋，恢复平衡。","蜷成一团，闭眼休息。","跟着目标移动，途中会转向。",
                "加快脚步追赶移动的目标。","穿过传送门，重新靠近目标。","抬头向四周张望。",
                "压低前身，拉伸背部。","抬起前爪，轻轻擦脸。","屈身蓄力后扑向前方。",
                "拱起后背，发出警告。","用爪拨动面前的小球。","低头梳理身上的毛。","安静地注视前方的指针。"
            };
            void InitializeClips()
            {
                SelectedClip="look";
                var rows=Find<StackPanel>("Clips");
                foreach(string slot in ActionIndex.Slots.Concat(BehaviorBook.Gestures.Select(g=>g.Key))){
                    string id=slot;
                    var b=Command("Clip_"+id,"",()=>ShowClip(id));
                    var row=new DockPanel();
                    DockTo(row,Caption(id,12),Dock.Right);
                    row.Children.Add(Caption("▷    "+Title(id),13,true));
                    b.Content=row;
                    b.HorizontalContentAlignment=HorizontalAlignment.Stretch;
                    b.Padding=new Thickness(11,8,11,8);
                    b.Margin=new Thickness(0,0,0,4);
                    rows.Children.Add(b);clips.Add(id,b);
                }
                var note=Find<TextBox>("Note");
                note.TextChanged+=(s,e)=>{
                    if(loading)return;
                    if(note.Text==Description(SelectedClip))book.Notes.Remove(SelectedClip);
                    else book.Notes[SelectedClip]=note.Text;
                    Changed();
                };
                Bind("Joint",()=>Leave("joint"));
                Bind("Assistant",()=>Leave("assistant"));
            }
            static string Description(string slot){
                int index=Array.IndexOf(ActionIndex.Slots,slot);
                return index>=0?Descriptions[index]:BehaviorBook.Gestures.Single(g=>g.Key==slot).Note;
            }
            void ShowClip(string id)
            {
                SelectedClip=id;
                foreach(var pair in clips)Select(pair.Value,pair.Key==id);
                string value;
                loading=true;
                Label("ClipId").Text=id;
                Label("ClipName").Text=Title(id);
                Find<TextBox>("Note").Text=book.Notes.TryGetValue(id,out value)?value:Description(id);
                loading=false;
                Find<ScrollViewer>("ShelfScroll").ScrollToHome();
                string use=BehaviorBook.Playable.Contains(id)?"可用于行为编排":"移动与输入专用片段";
                bool procedural=!ActionIndex.Slots.Contains(id);
                Btn("Joint").IsEnabled=Btn("Assistant").IsEnabled=!procedural;
                if(procedural)use="可在行为库调整时长与顺序，姿态由引擎生成";
                stage.Solo(id,"动画库",Title(id)+"  /  "+use+"。在右侧可编辑动作描述。");
            }
        }
    }
}
