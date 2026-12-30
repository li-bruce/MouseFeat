using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using Microsoft.Win32;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        ActionIndex index;
        ActionIndex.Item inspecting;
        bool temporarySource;
        StackPanel designBody;
        DockPanel designHeading;
        UniformGrid designFoot;
        ScrollViewer designScroll;
        internal FrameworkElement DesignView {get;private set;}
        internal string DraftName {get{return pet.Name;}}
        internal Options DraftOptions {get{return options;}}
        internal Pet DraftPet {get{return pet;}}

        void InitializeDesignTools()
        {
            Btn("BuiltIn").Click+=(s,e)=>{mine=false;builtInOnly=true;Cards(false);};
            Get<ComboBox>("TagFilter").SelectionChanged+=(s,e)=>{
                var box=Get<ComboBox>("TagFilter");
                if(updatingFilter || box.SelectedIndex<0)return;
                tagFilter=box.SelectedIndex==0?"":((string)box.SelectedItem).Substring(2);
                if(AtHome)Cards(false);
            };
            Btn("SaveAs").Click+=(s,e)=>Try(SaveAsCopy);
            Btn("TagPet").Click+=(s,e)=>Try(()=>SetLabels(tagKey));
            Btn("PaintCoat").Click+=(s,e)=>Try(()=>EditCoat());
            Btn("ActionTab").Click+=(s,e)=>Try(OpenIndex);
            Btn("BindingsTab").Click+=(s,e)=>Try(OpenEventList);
            Btn("AssistantTab").Click+=(s,e)=>Try(OpenAssistant);
            Btn("AiSettings").Click+=(s,e)=>Try(ConfigureAssistant);
        }
        void ResetDesignTools(Pet value,Options preset,bool example)
        {
            bool saved=scene==0?Personal(value) && !example:preset!=null && !String.IsNullOrEmpty(preset.SceneName);
            tagKey=ModeName+":"+scene+":"+(saved?"custom:":"builtin:")+(scene==0?value.Name:SceneTitle);
            Btn("TagPet").Visibility=imported && !example?Visibility.Collapsed:Visibility.Visible;
            Btn("SaveAs").Content="保存到个人库";
            Btn("SaveAs").Visibility=scene==0?Visibility.Visible:Visibility.Collapsed;
            index=null;inspecting=null;
            ResetAssistant();
        }
        void LeaveDesignTool()
        {
            if(toolPage==ToolPage.Assistant){EndComparison();StopAssistant();proposal=null;}
            RestoreStage();
            designBody=null;designFoot=null;designHeading=null;designScroll=null;
            DesignView=null;inspecting=null;
        }
        void RestoreStage()
        {
            alternatePreview=null;
            if(!temporarySource || pet==null)return;
            if(pet.IsMesh && toolPage==ToolPage.Catalog)stage.BindMesh(pet.Mapping);
            else stage.Change(pet,scene);
            stage.ClipSeconds=0;
            temporarySource=false;
        }

        static T Identify<T>(T item,string id) where T:FrameworkElement
        {
            AutomationProperties.SetAutomationId(item,id);
            return item;
        }
        static TextBlock Caption(string text,int size=13,bool emphasis=false)
        {
            return new TextBlock{Text=text,FontSize=size,VerticalAlignment=VerticalAlignment.Center,
                FontWeight=emphasis?FontWeights.SemiBold:FontWeights.Normal,
                Foreground=Color(emphasis?"#262830":"#686B72"),TextTrimming=TextTrimming.CharacterEllipsis};
        }
        Button Cmd(string title,Action click,string id=null,bool primary=false)
        {
            var button=new Button{Content=title,MinHeight=32,Padding=new Thickness(9,4,9,4),FontSize=13};
            if(primary)button.Style=(Style)win.FindResource("Primary");
            if(id!=null)Identify(button,id);
            button.Click+=(s,e)=>Try(click);
            return button;
        }
        static void DockTo(DockPanel host,UIElement child,Dock side)
        {
            DockPanel.SetDock(child,side);host.Children.Add(child);
        }
        static ComboBox Choice(string id,string[] names,int selected,Action<int> picked)
        {
            var box=Identify(new ComboBox{Height=33,FontSize=13,ItemsSource=names,SelectedIndex=selected,
                VerticalContentAlignment=VerticalAlignment.Center,MaxDropDownHeight=290},id);
            box.SelectionChanged+=(s,e)=>{if(box.SelectedIndex>=0)picked(box.SelectedIndex);};
            return box;
        }
        TextBlock FieldRow(string title,Control editor,double width=106)
        {
            var row=new DockPanel{Margin=new Thickness(0,5,0,5)};
            var label=Caption(title);label.Width=width;
            AutomationProperties.SetName(editor,title);row.Children.Add(label);row.Children.Add(editor);
            designBody.Children.Add(row);
            return label;
        }
        void Subhead(string text)
        {
            var label=Caption(text,14,true);label.Margin=new Thickness(0,13,0,7);designBody.Children.Add(label);
        }
        void Design(ToolPage page,string nav,string title)
        {
            if(toolPage!=page)ShowTool(page);
            Section(nav);
            var panel=new DockPanel{Margin=new Thickness(19,16,19,16)};
            designHeading=new DockPanel{Height=34,Margin=new Thickness(0,0,0,12)};
            designHeading.Children.Add(Caption(title,18,true));
            DockTo(panel,designHeading,Dock.Top);
            designFoot=new UniformGrid{Rows=1,Margin=new Thickness(-3,12,-3,0)};
            DockTo(panel,designFoot,Dock.Bottom);
            designBody=new StackPanel{Margin=new Thickness(0,0,3,2)};
            designScroll=new ScrollViewer{Content=designBody,HorizontalScrollBarVisibility=ScrollBarVisibility.Disabled,
                VerticalScrollBarVisibility=ScrollBarVisibility.Auto};
            panel.Children.Add(designScroll);
            DesignView=panel;
            Get<ContentControl>("ToolHost").Content=panel;
        }
        void Footer(params Button[] items)
        {
            designFoot.Columns=items.Length;
            foreach(var b in items){b.Height=39;b.Margin=new Thickness(3,0,3,0);designFoot.Children.Add(b);}
        }
        void HeaderCommand(Button b)
        {
            DockPanel.SetDock(b,Dock.Right);
            designHeading.Children.Insert(0,b);
        }

        string[] Sources()
        {
            return pet.IsMesh?stage.Catalog.Names:Sprite(pet)?FrameSlots.Sources(pet):new string[0];
        }
        ActionIndex CurrentIndex()
        {
            if(index!=null)return index;
            var basis=pet.Copy();
            if(scene!=0)basis.ActionBook=options.Grouping;
            index=ActionIndex.Open(basis,options.Cat3D,Sources());
            if(scene==2)index.Actions.RemoveAll(x=>x.Slot>=15);
            return index;
        }
        string ActionName(ActionIndex.Item item)
        {
            if(!String.IsNullOrEmpty(item.Label))return item.Label;
            if(item.Custom)return NamedMotions.Get(pet,item.Id).Name;
            if(item.Source)return item.Id.Substring(6);
            int n=item.Slot;
            if(n>=15)return ActivityNames[n-11];
            if(scene==2 && n<=3)return new[]{"悬游","游动","加速游动","抢饵"}[n];
            return Feline && n<8?CatTitles[n]:ClipTitles[n];
        }
        void Audition(ActionIndex.Item item)
        {
            RestoreStage();
            stage.ClipSeconds=0;
            int action=item.PlayId;
            if(toolPage==ToolPage.Catalog)SetInput(false);
            if(item.Custom){
                var entry=NamedMotions.Get(pet,item.Id);
                alternatePreview=AuditionOptions(pet,options,entry);
                action=RigEditor.PlayId(entry.Base);
            }else if(item.Source){
                var tmp=pet.Copy();
                BindSource(tmp,"idle",item.Id.Substring(6));
                if(pet.IsMesh)stage.BindMesh(tmp.Mapping);
                else stage.Change(tmp);
                temporarySource=true;action=0;
                if(pet.IsMesh)stage.ClipSeconds=stage.Catalog.Seconds(item.Id.Substring(6));
            }else if(scene==1 && toolPage==ToolPage.Catalog && item.Slot<8){
                // A running chase scene owns the locomotion state. Isolate the
                // requested pose until we go back to the interactive scene.
                stage.Change(pet,0);temporarySource=true;
            }
            Play(action);
            HighlightMotion(item.Id);Label("NowPlaying").Text=ActionName(item);
            Label("DemoLabel").Text=item.Custom?"自定义":item.Source?"素材":item.Id;
            Label("Tip").Text=item.Source?"素材试播":ActionIndex.GroupNames[Array.IndexOf(ActionIndex.Groups,item.Group)]+"   /   "+ActionName(item);
        }
        void TouchDraft()
        {
            if(scene!=0)return;
            if(!dirty && !imported && Same(pet.Name,baseline.Name))Get<TextBox>("NameBox").Text=Unique(pet.Name);
            dirty=true;UpdateButton();
        }
        void StoreIndex()
        {
            if(scene==0){pet.ActionBook=index.Write();TouchDraft();}
            else options.Grouping=index.Write();
        }
        internal static void BindSource(Pet target,string slot,string source)
        {
            int i=Array.IndexOf(Motions,slot);
            if(i<0)throw new InvalidDataException("动作不支持替换素材。");
            if(target.IsMesh){
                var map=MeshAsset.Bindings.Read(target.Mapping);
                map.Clips[i]=source;target.Mapping=map.Write();
            }else if(Sprite(target))FrameSlots.Bind(target,slot,source);
            else throw new InvalidDataException("请打开帧包或 GLB 作品。");
        }
        void AssignSource(string slot,string source)
        {
            var next=pet.Copy();BindSource(next,slot,source);
            if(next.IsMesh)stage.BindMesh(next.Mapping);
            else stage.Change(next);
            temporarySource=false;
            pet=next;TouchDraft();
            var target=index.Actions.First(x=>x.Id==slot);
            InspectAction(target);RevealMotion(target);
        }

        void InspectAction(ActionIndex.Item item)
        {
            Design(ToolPage.Catalog,"ActionTab",ActionName(item));
            inspecting=item;
            int folder=Array.IndexOf(ActionIndex.Groups,item.Group);
            HeaderCommand(Cmd("事件绑定",OpenEventList,"GoEventsHeader"));
            Audition(item);
            string[] names=Sources();
            var title=Identify(new TextBox{Text=ActionName(item),Height=33,MaxLength=32,VerticalContentAlignment=VerticalAlignment.Center,
                Padding=new Thickness(7,0,7,0),BorderBrush=Color("#D7D6D1")},"ActionLabel");
            title.TextChanged+=(s,e)=>{
                var name=title.Text.Trim();
                if(name.Length==0 || name==ActionName(item))return;
                Try(()=>{ActionIndex.CheckLabel(name);item.Label=name;StoreIndex();
                    if(railRows.ContainsKey(item.Id)){
                        ((TextBlock)railRows[item.Id].Content).Text=name;
                        AutomationProperties.SetName(railRows[item.Id],"编辑 "+name);
                        AutomationProperties.SetName(railPlayers[item.Id],"试播 "+name);
                        railRows[item.Id].ToolTip="编辑「"+name+"」";
                        railPlayers[item.Id].ToolTip="试播「"+name+"」";
                    }
                    Label("NowPlaying").Text=name;
                    ((TextBlock)designHeading.Children[1]).Text=name;});
            };
            FieldRow("显示名称",title);
            FieldRow("分类",Choice("ActionGroup",ActionIndex.GroupNames,folder,i=>Try(()=>{
                item.Group=ActionIndex.Groups[i];StoreIndex();RevealMotion(item);
            })));
            if(item.Custom)NamedDetails(item);
            else if(item.Source){
                if(Sprite(pet))StripControls("idle");
                Subhead("把这个片段用于");
                var targets=index.Actions.Where(x=>x.Slot>=0 && x.Slot<Motions.Length).ToArray();
                var combo=Choice("Destination",targets.Select(x=>ActionName(x)+"  ·  "+x.Id).ToArray(),11,i=>{});
                FieldRow("替换动作",combo);
                designBody.Children.Add(Cmd("绑定并预览",()=>AssignSource(targets[combo.SelectedIndex].Id,item.Id.Substring(6)),"BindSource",true));
                Subhead("随机播放");
                designBody.Children.Add(Caption("选择张望、伸懒腰、洗脸或扑玩，再设置抽取权重。",12));
            }else{
                if(pet.IsMesh || Sprite(pet)){
                    var current=pet.IsMesh?MeshAsset.Bindings.Read(pet.Mapping).Clips[item.Slot]:FrameSlots.Source(pet,item.Id);
                    string inherited=pet.IsMesh?(item.Slot==0 && names.Length>0?"请选择待机动画":"自动补位"):
                        "自动 · "+(names.Contains(item.Id)?item.Id:FrameSlots.Resolved(pet,item.Id));
                    var choices=new[]{inherited}.Concat(names).ToArray();
                    FieldRow("动画素材",Choice("ActionSource",choices,Array.IndexOf(names,current)+1,
                        i=>Try(()=>AssignSource(item.Id,i>0?names[i-1]:""))));
                    if(pet.IsMesh)designBody.Children.Add(Cmd("查看 GLB 动画映射",()=>{
                        ShowMesh();SelectGroup(item.Slot<4?0:item.Slot<8?1:item.Slot<11?2:3);InspectClip(item.Slot);
                    },"ToGlb"));
                    else StripControls(item.Id);
                }else if(is3D && item.Slot>=0)
                    designBody.Children.Add(Cmd("编辑关节与关键帧  ›",()=>OpenJointAction(item.Id),"ToJoints",true));
                else designBody.Children.Add(Caption(item.Required?"基础动作   ·   "+item.Id:"程序动作   ·   "+item.Id,12));
                if(item.Slot>=11){
                    var namesOfWeights=new[]{"Look","Stretch","Groom","Play","Arch","Ball","Lick"};
                    var field=typeof(Options).GetField(namesOfWeights[item.Slot-11]+"Weight");
                    FieldRow("随机权重",Choice("ActionWeight",Enumerable.Range(0,11).Select(n=>n==0?"关闭":n.ToString()).ToArray(),
                        (int)field.GetValue(options),n=>field.SetValue(options,n)));
                }
                if(PetBindings.Codes.Contains(item.Id)){
                    Subhead("触发事件");
                    var current=PetBindings.Read(options.Bindings);
                    var bound=PetBindings.Keys.Where(k=>current.ContainsKey(k)?current[k]==item.Id:
                        Settings.SavedMapping(Array.IndexOf(PetBindings.Keys,k))==Array.IndexOf(PetBindings.Codes,item.Id)).ToArray();
                    var pick=Choice("NewEvent",PetBindings.Events,bound.Length==0?1:Array.IndexOf(PetBindings.Keys,bound[0]),i=>{});
                    var row=new DockPanel();
                    var link=Cmd("绑定",()=>{
                        SetEvent(PetBindings.Keys[pick.SelectedIndex],item.Id);
                        InspectAction(item);
                    },"LinkEvent");link.Margin=new Thickness(8,0,0,0);
                    DockTo(row,link,Dock.Right);row.Children.Add(pick);designBody.Children.Add(row);
                    foreach(string eventKey in bound){
                        string key=eventKey;
                        var line=new DockPanel{Margin=new Thickness(0,5,0,0)};
                        DockTo(line,Cmd("解除",()=>{SetEvent(key,"none");InspectAction(item);}),Dock.Right);
                        line.Children.Add(Caption(PetBindings.Events[Array.IndexOf(PetBindings.Keys,key)]+"  →  "+ActionName(item)+(current.ContainsKey(key)?"":"   ·   继承")));
                        designBody.Children.Add(line);
                    }
                }else{
                    Subhead("自动触发");
                    designBody.Children.Add(Cmd("配置追赶条件  ›",RulesTab));
                }
            }
            if(scene==0){
                var ask=Cmd("用 AI 编辑此动作",()=>{string id=item.Id;OpenAssistantFor(id);},"AiForAction");
                ask.Margin=new Thickness(0,7,0,0);designBody.Children.Add(ask);
            }
            Footer(Cmd("导出动作",()=>ExportMotion(item),"ExportMotion"),Cmd("应用到桌面",Apply,"UseAction",true));
            Note(item.Custom?"自定义动作 · 复制到目标动作后参与桌面播放":item.Source?"备选片段 · 绑定后参与播放":item.Required?"必备角色 · 更换素材不会移除动作":"动作分类用于整理，播放由事件和权重决定。");
        }
        void StripControls(string slot)
        {
            var frames=new UniformGrid{Rows=1,Margin=new Thickness(-2,4,-2,4)};
            foreach(var d in new[]{-1,0,1}){
                int step=d;
                var b=Cmd(d<0?"上一帧":d>0?"下一帧":"定格 / 播放",()=>{
                    stage.Seek(step);stage.Render(options,true);ShowFrame();
                    Btn("PauseDemo").Content="暂停";Label("DemoLabel").Text=stage.Counter;
                },d<0?"PrevStrip":d>0?"NextStrip":"FreezeStrip");
                b.Margin=new Thickness(2);frames.Children.Add(b);
            }
            designBody.Children.Add(frames);
            designBody.Children.Add(Caption(stage.Info(slot),12));
        }
        void SetEvent(string key,string code)
        {
            PetBindings.Set(options,key,code);
            if(scene==0 && code!="" && code!="none")options.ChasePlay=true;
        }
        void OpenEventList()
        {
            Design(ToolPage.Bindings,"BindingsTab","事件绑定");
            HeaderCommand(Cmd("恢复继承",()=>{options.Bindings="";OpenEventList();},"InheritAll"));
            var codes=PetBindings.Codes.Take(Feline?19:16).ToArray();
            var titles=codes.Select((code,i)=>{
                var action=CurrentIndex().Actions.FirstOrDefault(x=>x.Id==code);
                return action==null?PetBindings.Titles[i]:ActionName(action);
            }).ToArray();
            for(int i=0;i<PetBindings.Keys.Length;i++){
                string key=PetBindings.Keys[i];
                int j=Settings.SavedMapping(i);
                string inherited=j>=0 && j<PetBindings.Titles.Length?PetBindings.Titles[j]:"全局";
                var list=new[]{"继承 · "+inherited}.Concat(titles).ToArray();
                var box=Choice("Bind_"+key,list,Array.IndexOf(codes,PetBindings.Get(options,key))+1,n=>Try(()=>{
                    string code=n==0?"":codes[n-1];SetEvent(key,code);
                    int slot=Array.IndexOf(ActionIndex.Slots,code);
                    if(slot>=0){
                        var item=CurrentIndex().Actions.First(x=>x.Id==code);
                        Audition(item);
                    }
                    var toggle=designBody.Children.OfType<CheckBox>().FirstOrDefault();
                    if(toggle!=null)toggle.IsChecked=options.ChasePlay;
                }));
                var caption=FieldRow(PetBindings.Events[i],box,91);
                if(key=="Middle"){
                    Action update=()=>{
                        bool pin=box.SelectedIndex==0?j==1:box.SelectedIndex==2;
                        caption.Text=pin?"中键双击":"中键按下";AutomationProperties.SetName(box,caption.Text);
                    };
                    box.SelectionChanged+=(s,e)=>update();update();
                }
            }
            if(scene==0){
                var enable=Identify(new CheckBox{Content="应用后开启互动",IsChecked=options.ChasePlay,Margin=new Thickness(0,6,0,0)},"EnableBindings");
                enable.Click+=(s,e)=>options.ChasePlay=enable.IsChecked==true;
                designBody.Children.Add(enable);
            }
            Footer(Cmd("动作列表",OpenIndex),Cmd("应用到桌面",Apply,"ApplyEvents",true));
            Label("DemoLabel").Text="动作试播";
            Note("仅此作品 · Ctrl + Alt + M 切换互动。追赶时连击先执行追赶规则。");
        }

        // WPF treats "pet.json" as a single final extension on some framework
        // versions. Resolve the chosen format before the overwrite question.
        string ExportPath(string name,string filters,params string[] extensions)
        {
            var dialog=new SaveFileDialog{FileName=name,AddExtension=false,OverwritePrompt=false,Filter=filters};
            if(dialog.ShowDialog(win)!=true)return null;
            string path=dialog.FileName,ext=extensions[dialog.FilterIndex-1];
            foreach(string suffix in extensions)
                if(path.EndsWith(suffix,StringComparison.OrdinalIgnoreCase)){path=path.Substring(0,path.Length-suffix.Length);break;}
            if(ext.EndsWith(".json") && path.EndsWith(".json",StringComparison.OrdinalIgnoreCase))path=path.Substring(0,path.Length-5);
            path+=ext;
            return File.Exists(path) && !Confirm("覆盖已有文件「"+Path.GetFileName(path)+"」？")?null:path;
        }
        void ExportMotion(ActionIndex.Item item)
        {
            string name=item.Custom?"motion":item.Source?"clip":item.Id;
            string path=ExportPath(name,pet.IsMesh?"动作配置 · 同名动画引用|*.motion.json|单段 GLB · 包含模型和原始缓冲|*.glb":"可复用动作|*.motion.json",
                ".motion.json",".glb");
            if(path==null)return;
            if(pet.IsMesh && path.EndsWith(".glb",StringComparison.OrdinalIgnoreCase)){
                if(!Confirm("单段 GLB 会保留整个模型和原始二进制缓冲，其中可能包含其他动作的采样数据。继续导出吗？"))return;
                File.WriteAllBytes(path,GlbExport.Single(pet,MotionExchange.MeshSource(pet,item)));
            }else File.WriteAllText(path,MotionExchange.Export(pet,options,item),new System.Text.UTF8Encoding(false));
            Note("已导出 "+Path.GetFileName(path));
        }
        void ReadMotionFile()
        {
            var dialog=new OpenFileDialog{Filter="动作配置|*.motion.json"};
            if(dialog.ShowDialog(win)==true)ImportMotion(dialog.FileName);
        }
        internal void ImportMotion(string path)
        {
            var next=pet.Copy();var opt=options.Copy();
            if(scene!=0)next.ActionBook=opt.Grouping;
            string id=MotionExchange.Import(next,opt,Packs.ReadText(path,MotionExchange.Limit));
            if(scene==0 && opt.Bindings!=options.Bindings && PetBindings.Read(opt.Bindings).ContainsValue(id))
                opt.ChasePlay=true;
            if(scene!=0){opt.Grouping=next.ActionBook;next.ActionBook=null;}
            stage.Change(next,scene);temporarySource=false;
            pet=next;options=opt;TouchDraft();Sync();
            index=null;RefreshRail();
            var row=CurrentIndex().Actions.FirstOrDefault(x=>x.Id==id);
            if(row!=null){InspectAction(row);RevealMotion(row);}
        }
    }
}
