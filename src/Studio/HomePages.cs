using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    // One destination survives opening a project. Settings cover that project
    // temporarily, without a second editor, animation clock or history stack.
    internal sealed partial class Studio
    {
        enum Hub { Start, Library, Create, Learn }
        static readonly string[] hubPages={"StartPage","Home","CreatePage","LearnPage"};
        static readonly string[] hubLinks={"HomeNav","LibraryPageNav","CreateNav","LearnNav"};
        static readonly string[] hubTitles={"首页","桌宠库","创作中心","使用指南"};
        Hub landing;
        bool resettingHub,isPaused;
        int lesson;
        Action lessonAction;
        bool? studyMode,playMode;
        BitmapSource[] studyPoses;
        int[] studyFrames;
        int selectedPose;

        void SelectSection(Button tab,bool selected)
        {
            tab.Background=selected?Color("#FCE8DE"):Brushes.Transparent;
            tab.Foreground=Color(selected?"#AC3E23":"#50525A");
            tab.FontWeight=selected?FontWeights.SemiBold:FontWeights.Normal;
        }
        void UpdateDesktopBadge()
        {
            Get<System.Windows.Shapes.Ellipse>("LiveDot").Fill=Color(isPaused?"#C28B38":"#418567");
            Label("DesktopPet").Text=(isPaused?"已暂停":"桌面陪伴中")+"    "+DesktopSummary;
            Btn("ManageDesktop").Content=SceneSuspended?"调整已保存场景  ›":"调整当前桌宠  ›";
        }
        void SetupHome()
        {
            for(int i=0;i<hubLinks.Length;i++){
                var destination=(Hub)i;
                Btn(hubLinks[i]).Click+=(s,e)=>Try(()=>ShowHub(destination));
            }
            Btn("ManageDesktop").Click+=(s,e)=>Try(OpenDesktopPet);
            Btn("BrowsePets").Click+=(s,e)=>Try(()=>ShowHub(Hub.Library));
            Btn("StartCreate").Click+=(s,e)=>Try(()=>ShowHub(Hub.Create));
            Btn("LearnLink").Click+=(s,e)=>Try(()=>ShowHub(Hub.Learn));
            Btn("StartPlay").Click+=(s,e)=>Try(()=>{Choose(DefaultCat,false);Play(8);});
            Btn("StartAI").Click+=(s,e)=>Try(AssistantForCat);
            Btn("CreateAI").Click+=(s,e)=>Try(AssistantForCat);
            Btn("CreateSkin").Click+=(s,e)=>Try(()=>{Choose(DefaultCat,false);Tab(true);});
            Btn("CreateImport").Click+=(s,e)=>Try(ChooseFile);
            Btn("CreateMotion").Click+=(s,e)=>Try(OpenMotionLesson);
            Get<Image>("ArtShelf").Source=ShortcutArt.Picture("library");
            Get<Image>("ArtFilm").Source=ShortcutArt.Picture("create");
            Get<Image>("ArtWand").Source=ShortcutArt.Picture("ai");
            for(int i=0;i<5;i++){
                int page=i;
                Btn("Lesson"+i).Click+=(s,e)=>Try(()=>OpenLesson(page));
            }
            Btn("LessonGo").Click+=(s,e)=>Try(lessonAction);
        }
        void OpenDesktopPet()
        {
            // The open workshop can differ from the pet currently running.
            // Resolve by identity, never by the first card in a filtered shelf.
            bool models=Active3D();
            int mode=Array.IndexOf(SceneKeys,committed.Scene);
            var current=mode>0?originals[0]:committed.FullCat?fullCat:library.FirstOrDefault(p=>Same(p.Name,committed.Selected));
            if(current==null)throw new InvalidDataException("在本地库找不到当前桌宠。请先导入原作品。");
            var value=mode>0?current:catalog.Resolve(current);
            if(models!=is3D)ChangeWorkspace(models,Hub.Start);
            Choose(value,false,Math.Max(0,mode),mode>0?committed:null);
        }
        void AssistantForCat()
        {
            Choose(DefaultCat,false);
            OpenAssistant();
        }
        void OpenMotionLesson()
        {
            int key=studyMode==is3D?studyFrames[selectedPose]:1;
            var opt=new Options{ChasePlay=true,ScenePointer="laser"};
            Choose(workspace.Example(this,opt),true,0,null,true);
            if(is3D){
                OpenJointAction("click");Rig.SelectFrame(key);
            }else{
                InspectById("click");
                stage.Seek(key);ShowFrame();
                Btn("PauseDemo").Content="继续";
            }
        }
        void ShowHub(Hub destination)
        {
            if(destination!=Hub.Create && studyMode.HasValue)ReleaseStudy();
            landing=destination;
            Page(false);
            switch(destination){
                case Hub.Start:
                    UpdateDesktopBadge();
                    if(playMode!=is3D){
                        var art=Get<Border>("Panorama");
                        if(!(art.Background is DrawingBrush))art.Background=HomeArt.Landscape();
                        Label("PlayTitle").Text=DefaultCat.Name;
                        Label("PlayIntro").Text=is3D?"完整版 · 移动鼠标，试试追逐与扑击。":"移动鼠标，让墨团跟着你。";
                        Get<Image>("PlayArt").Source=is3D?FullCatPortrait(3):Stage.Portrait(DefaultCat,0,0,false,"",3);
                        playMode=is3D;
                    }
                    break;
                case Hub.Library:
                    RefreshTags();Cards();break;
                case Hub.Create:
                    PrepareStudio();break;
                case Hub.Learn:
                    OpenLesson(lesson);break;
            }
        }

        // Cache a single contact strip for the active workshop. Its poses
        // come from the same renderer as the example, with no idle animation.
        void PrepareStudio()
        {
            if(studyMode==is3D)return;
            Label("MotionToolTitle").Text=is3D?"关节与关键帧":"逐帧动画";
            Label("StudyCaption").Text=is3D?"黑炭  /  探爪关键帧":"墨团  /  探爪选帧";
            Label("AssetToolTitle").Text=is3D?"导入自己的模型":"导入自己的画稿";
            Label("AssetToolCaption").Text=is3D?"GLB 模型、骨架配置与完整作品":"PNG、帧包与 Aseprite 图集";
            var strip=Get<UniformGrid>("StudyFrames");
            strip.Children.Clear();
            if(is3D){
                var data=new Options();
                var cat=workspace.Example(this,data);
                int count=RigEditor.FrameCounts(data.CatRig)[Array.IndexOf(Clips.AllStates,"click")];
                studyFrames=Enumerable.Range(0,count).ToArray();
                studyPoses=new BitmapSource[count];
                using(var view=new NativePreview(cat,0)){
                    view.Rig(data.CatRig);
                    for(int i=0;i<studyPoses.Length;i++){
                        var bmp=new WriteableBitmap(502,320,144,144,PixelFormats.Pbgra32,null);
                        double phase=(double)i/count;
                        view.Draw(bmp,new NativePreview.Frame{Action=3,Size=100,Outline=1,Time=phase,
                            Delta=.016,Cat3D=1,RigPhase=1+phase});
                        bmp.Freeze();studyPoses[i]=bmp;
                    }
                }
            }else{
                // Use the bundled 2D sheet at its real cell boundaries. A tiny
                // native viewport would clip the paws on full extension.
                using(var bytes=new MemoryStream(Import.Resource("kit/examples/ink-cat-2d.zip")))
                using(var archive=new ZipArchive(bytes,ZipArchiveMode.Read))
                using(var input=archive.GetEntry("click.png").Open())
                using(var bytesOfSheet=new MemoryStream()){
                    // A compressed entry is forward-only. Give WIC a seekable
                    // source so decoding is complete before disposing the ZIP.
                    input.CopyTo(bytesOfSheet);bytesOfSheet.Position=0;
                    var sheet=BitmapFrame.Create(bytesOfSheet,BitmapCreateOptions.PreservePixelFormat,BitmapCacheOption.OnLoad);
                    int cell=sheet.PixelHeight,count=sheet.PixelWidth/cell;
                    studyPoses=new BitmapSource[Math.Min(count,6)];
                    studyFrames=new int[studyPoses.Length];
                    for(int i=0;i<studyPoses.Length;i++){
                        int n=(int)Math.Round((count-1)*i/(double)Math.Max(1,studyPoses.Length-1));
                        studyFrames[i]=n;
                        var pose=new WriteableBitmap(new CroppedBitmap(sheet,new Int32Rect(n*cell,0,cell,cell)));
                        pose.Freeze();studyPoses[i]=pose;
                    }
                }
            }
            strip.Columns=studyPoses.Length;
            for(int i=0;i<studyPoses.Length;i++){
                int n=i;
                var button=Cmd("",()=>SelectPose(n),"StudyPose"+n);
                var image=new Image{Source=studyPoses[i],Stretch=Stretch.Uniform};
                RenderOptions.SetBitmapScalingMode(image,BitmapScalingMode.HighQuality);
                button.Content=image;
                button.ToolTip="预览探爪第 "+(studyFrames[n]+1)+" 帧";
                System.Windows.Automation.AutomationProperties.SetName(button,(string)button.ToolTip);
                button.Padding=new Thickness(1);button.Margin=new Thickness(2);
                button.HorizontalContentAlignment=HorizontalAlignment.Stretch;
                button.VerticalContentAlignment=VerticalAlignment.Stretch;
                strip.Children.Add(button);
            }
            studyMode=is3D;
            SelectPose(Math.Min(is3D?1:2,studyPoses.Length-1));
        }
        void SelectPose(int index)
        {
            selectedPose=index;
            Get<Image>("StudyCat").Source=studyPoses[index];
            string frame="第 "+(studyFrames[index]+1)+" 帧";
            Label("StudyFrameLabel").Text=frame;
            Label("MotionToolCaption").Text=is3D?"编辑探爪"+frame+"，拖动关节调整姿态":"从探爪"+frame+"开始，检查帧序列与节奏";
            var controls=Get<UniformGrid>("StudyFrames").Children;
            for(int i=0;i<controls.Count;i++){
                var button=(Button)controls[i];
                button.BorderBrush=i==index?Color("#BD4D2B"):Brushes.Transparent;
                button.Background=i==index?Brushes.White:Color("#AEFFFFFF");
            }
        }
        void ReleaseStudy()
        {
            Get<Image>("StudyCat").Source=null;
            Get<UniformGrid>("StudyFrames").Children.Clear();
            studyPoses=null;studyFrames=null;
            studyMode=null;
        }

        void OpenLesson(int page)
        {
            lesson=page;
            for(int i=0;i<5;i++){
                var b=Btn("Lesson"+i);
                b.Background=i==page?Color("#292932"):Brushes.Transparent;
                b.Foreground=i==page?Brushes.White:Color("#5A5B62");
            }
            switch(page){
                case 0:
                    Lesson("library","把第一只桌宠带到桌面","试播和编辑时，桌面上的伙伴会保持原样。",
                        "选择作品","在桌宠库选「内置」或「个人库」，点作品卡上的「预览」。",
                        "先试试动作","点动作右侧的播放图标。想让它跟着鼠标动，点「开启互动」，再移入画布。",
                        "应用到桌面","在「跟随与显示」调节大小与间距，点「应用到桌面」。双击托盘图标可以再打开工坊。",
                        "打开桌宠库",()=>ShowHub(Hub.Library));break;
                case 1:
                    Lesson("create",is3D?"为黑炭调整探爪姿态":"检查一段逐帧动作",is3D?"拖动网格旋转视角，拖动圆点调整关节。":"每帧保持相同的画布大小与脚底基线。",
                        "打开动作示例","下方按钮会直接打开「必备动作 → 探爪」。点动作名编辑，点右侧三角形试播。",
                        is3D?"编辑关键帧":"逐帧检查",is3D?"在时间轴选中一帧，拖动关节或输入角度。插入补间后播放检查过渡。":"点「上一帧」和「下一帧」检查动作，回到播放状态后切换速度观察衔接。",
                        "复用动作","点「动作编辑」，配置触发事件。可单独导出动作，也可另存成新的桌宠。",
                        "打开探爪示例",OpenMotionLesson);break;
                case 2:
                    Lesson("ai","从一句话开始创作",is3D?"试试「生成一个点头动作」":"试试「暖橘色的猫，戴蓝色蝴蝶结」",
                        "打开"+DefaultCat.Name+"的 AI 创作",is3D?"点「本地指令」可生成点头、挥爪等动作。在关节页选中一帧，也可点「AI 微调此帧」。":"点「填入示例」查看配色和事件方案。也可以复制任务，再粘贴外部模型的方案。",
                        "按需连接云端","点「接口设置」填写模型和密钥。点「云端生成」后，服务会收到描述与相关配置。",
                        "检查并保存","查看预览后，选「用于草稿」继续编辑，或「保存到个人库」留下副本。",
                        "打开 AI 创作",AssistantForCat);break;
                case 3:
                    Lesson("library","导入自己的作品",is3D?"GLB  ·  .rig.json  ·  .pet.json":"PNG  ·  ZIP  ·  Aseprite JSON",
                        "准备文件",is3D?"从 Blender 导出带有蒙皮与动作的 GLB。黑炭的关键帧可使用 .rig.json。":"准备透明 PNG、按动作命名的 ZIP 帧包，或同名的 Aseprite JSON 与 PNG。",
                        "检查动作","从桌宠库点导入，核对待机、移动、点击与拖动。按需要调整素材与事件映射。",
                        "保存与分享","另存为个人作品。导出完整作品使用 .pet.json，单个动作使用 .motion.json。",
                        "查看制作指南",()=>workspace.Guide(this));break;
                default:
                    Lesson("create","让鼠标和桌宠配合","Ctrl + Alt + M   切换互动",
                        "开启互动","打开「全局设置 → 鼠标指令」，为按键和滚轮分配指令。桌宠不会截获系统的鼠标操作。",
                        "让桌宠休息","默认双击中键固定位置，再双击解除。固定期间可以播放自由动作。",
                        "留出阅读空间","在「道具与避让」设置阅读和打字避让。键盘操作可在「快捷键」中查看。",
                        "打开全局设置",()=>Page(true));break;
            }
        }
        void Lesson(string kind,string title,string tip,string first,string a,string second,string b,string last,string c,string go,Action action)
        {
            Get<Image>("LessonArt").Source=ShortcutArt.Picture(kind);
            Get<Border>("LessonPicture").Background=Color(kind=="ai"?"#F0EAFB":kind=="create"?"#DFF2ED":"#FFF2DC");
            Label("LessonTitle").Text=title;Label("LessonTip").Text=tip;
            Label("Step1").Text=first;Label("Detail1").Text=a;
            Label("Step2").Text=second;Label("Detail2").Text=b;
            Label("Step3").Text=last;Label("Detail3").Text=c;
            Btn("LessonGo").Content=go;lessonAction=action;
        }
    }
}
