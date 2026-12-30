using System;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        DesignService api;
        DesignPatch.Result proposal;
        CancellationTokenSource generating;
        string requestText="",replyText="",focusAction="";
        TextBox goalBox,answerBox;
        TextBlock feedback;
        Button generate,saveDesign,keepDesign,sampleDesign,pasteDesign,configureDesign;
        Expander payload;
        Button compareFrame;
        bool comparingOriginal;
        int frameTarget;
        double auditionPhase;
        string GoalText()
        {
            string text=requestText.Trim();
            if(text.Length==0)throw new InvalidDataException("请先描述希望改变的动作或外观。");
            return frameTarget>0 && !System.Text.RegularExpressions.Regex.IsMatch(text,@"第\s*[0-9一二三四五六七八九十]+\s*帧")
                ?"第"+frameTarget+"帧，"+text:text;
        }
        void CompareFrame(bool original)
        {
            if(proposal==null || proposal.Frame<=0)return;
            string id=proposal.Preview,slot=id;
            var next=original?options:proposal.Options;
            if(NamedMotions.IsCustom(id)){
                var source=original?pet:proposal.Pet;
                var entry=NamedMotions.Get(source,id);
                slot=entry.Base;
                next=AuditionOptions(source,next,entry);
            }
            alternatePreview=next;
            comparingOriginal=original;
            var clip=RigEditor.ExportClip(next.CatRig,slot);
            int count=NamedMotions.Frames(clip,slot).Length;
            auditionPhase=1.0+(proposal.Frame-1.0)/Math.Max(proposal.Frame,count);
            if(stage.Paused)stage.TogglePause();
            SetInput(false);
            SyncKey();
            Btn("PauseDemo").Content="播放";
            compareFrame.Visibility=Visibility.Visible;
            compareFrame.Content=original?"查看修改后":"对比原姿态";
            Label("DemoLabel").Text="第 "+proposal.Frame+" 帧  ·  "+(original?"修改前":"修改后");
            stage.Render(next,true);
        }
        void EndComparison()
        {
            if(auditionPhase==0 && !comparingOriginal)return;
            auditionPhase=0;SyncKey();
            if(comparingOriginal && proposal!=null){
                string id=proposal.Preview;
                alternatePreview=NamedMotions.IsCustom(id)?AuditionOptions(proposal.Pet,proposal.Options,NamedMotions.Get(proposal.Pet,id)):null;
            }
            comparingOriginal=false;
            if(compareFrame!=null)compareFrame.Content="对比原姿态";
            Btn("PauseDemo").Content="暂停";
            if(proposal!=null)Label("DemoLabel").Text="方案预览";
        }
        void StopAssistant()
        {
            if(generating!=null){generating.Cancel();generating=null;}
        }
        void ResetAssistant()
        {
            StopAssistant();proposal=null;frameTarget=0;requestText=replyText=focusAction="";
        }
        static TextBox Entry(string value,int height)
        {
            return new TextBox{Text=value,Height=height,BorderBrush=Color("#D7D6D1"),Padding=new Thickness(9,6,9,6),
                FontSize=13,VerticalContentAlignment=VerticalAlignment.Center,Margin=new Thickness(0,3,0,6)};
        }
        static TextBox Multiline(string value,int height,int limit)
        {
            var text=Entry(value,height);text.TextWrapping=TextWrapping.Wrap;text.AcceptsReturn=true;
            text.VerticalScrollBarVisibility=ScrollBarVisibility.Auto;text.VerticalContentAlignment=VerticalAlignment.Top;
            text.MaxLength=limit;return text;
        }
        void ConfigureAssistant()
        {
            if(api==null)api=DesignService.Load();
            var form=new Window{Title="AI 接口",Owner=win,Width=460,SizeToContent=SizeToContent.Height,
                ShowInTaskbar=false,ResizeMode=ResizeMode.NoResize,Background=Brushes.White,
                FontFamily=win.FontFamily,WindowStartupLocation=WindowStartupLocation.CenterOwner,Resources=win.Resources};
            var body=new StackPanel{Margin=new Thickness(24,20,24,22)};
            form.Content=body;
            body.Children.Add(Caption("云端模型",19,true));
            body.Children.Add(Caption("兼容 Chat Completions  ·  HTTPS",12));
            var endpoint=Entry(api.Endpoint,36);endpoint.MaxLength=1024;
            var model=Entry(api.Model,36);model.MaxLength=160;
            var effort=Entry(api.Effort,36);effort.MaxLength=40;
            var password=new PasswordBox{MaxLength=4096,Height=36,Padding=new Thickness(7),
                Margin=new Thickness(0,4,0,6),BorderBrush=Color("#D7D6D1")};
            var remember=new CheckBox{Content="为当前 Windows 用户记住密钥",IsChecked=api.ProtectedKey!="",Margin=new Thickness(0,5,0,10)};
            foreach(var f in new[]{new {Title="接口地址　·　基础地址或完整路径",Value=(Control)endpoint},
                new {Title="模型名称",Value=(Control)model},new {Title="推理强度　·　可选，留空使用服务默认值",Value=(Control)effort},
                new {Title="API 密钥",Value=(Control)password}}){
                var label=Caption(f.Title);label.Margin=new Thickness(0,12,0,0);
                body.Children.Add(label);body.Children.Add(f.Value);
            }
            // Existing secrets stay out of WPF controls. Once the endpoint is
            // edited, even restoring its original spelling needs explicit input.
            bool reuse=api.HasToken;
            var origin=Caption(reuse?"密钥已设置，留空沿用当前密钥。":"密钥仅用于此接口。",12);
            body.Children.Add(origin);
            endpoint.TextChanged+=(s,e)=>{
                reuse=false;password.Clear();remember.IsChecked=false;
                origin.Text="地址已更改，请重新填写密钥。";
            };
            password.PasswordChanged+=(s,e)=>{
                origin.Text=password.Password.Length>0?"密钥仅用于此接口。":reuse?"密钥已设置，留空沿用当前密钥。":"请填写此接口的密钥。";
            };
            body.Children.Add(remember);
            var notice=Caption("点击「云端生成」才会发送描述和当前动作、配色等配置。\n不发送桌面截图、个人库文件或原始模型。",12);
            notice.TextWrapping=TextWrapping.Wrap;body.Children.Add(notice);
            var row=new UniformGrid{Columns=3,Margin=new Thickness(-3,19,-3,0)};
            var clear=Cmd("清除配置",()=>{DesignService.Clear();api=new DesignService();form.DialogResult=true;});
            var close=Cmd("取消",()=>form.DialogResult=false);close.IsCancel=true;
            var save=Cmd("保存",()=>{
                try {
                    string key=password.Password;
                    if(key=="" && reuse && endpoint.Text==api.Endpoint)key=api.Token;
                    var next=new DesignService{Endpoint=endpoint.Text,Model=model.Text,Effort=effort.Text,Token=key};
                    next.Save(remember.IsChecked==true);api=next;form.DialogResult=true;
                }catch(Exception ex){notice.Text=ex.Message;notice.Foreground=Color("#A63429");}
            },null,true);
            foreach(var b in new[]{clear,close,save}){b.Margin=new Thickness(3);row.Children.Add(b);}
            body.Children.Add(row);
            if(form.ShowDialog()==true && !InSettings && toolPage==ToolPage.Assistant)OpenAssistantFor(focusAction,frameTarget);
        }
        string MakeRequest()
        {
            if(String.IsNullOrWhiteSpace(requestText))throw new InvalidDataException("请先描述希望改变的动作或外观。");
            return DesignPatch.Prompt(pet,options,Sources(),GoalText(),focusAction);
        }
        void OpenAssistant(){OpenAssistantFor("");}
        void StartInstruction(string slot,string goal,int frame=0)
        {
            replyText="";requestText=goal;focusAction=slot;frameTarget=frame;
            OpenAssistantFor(slot,frame);
            goalBox.Focus();
            goalBox.SelectAll();
        }
        void StartFrameEdit(string slot,int number)
        {
            StartInstruction(slot,"第"+number+"帧，再抬头5度，尾巴向左15度",number);
        }
        void LocalMotion()
        {
            if(generating!=null)return;
            try{
                answerBox.Text=DesignPatch.Offline(pet,options,GoalText(),focusAction);
                PreviewPatch();
            }catch(Exception ex){
                DiscardProposal();
                feedback.Foreground=Color("#A63429");
                feedback.Text=ex.Message;
            }
        }
        void OpenAssistantFor(string slot,int frame=0)
        {
            if(scene!=0)return;
            if(api==null)api=DesignService.Load();
            if(toolPage==ToolPage.Assistant){
                StopAssistant();DiscardProposal();
            }
            if(focusAction!=slot || frameTarget!=frame)requestText=replyText="";
            frameTarget=frame;
            Design(ToolPage.Assistant,"AssistantTab","AI 创作");
            focusAction=slot;
            configureDesign=Cmd("接口设置",ConfigureAssistant,"ConfigureApi");
            HeaderCommand(configureDesign);
            designBody.Children.Add(Caption(api.HasToken?"云端已配置，点「云端生成」才会发送描述":
                options.Cat3D?"本地指令可离线试用，支持新动作和关键帧微调":"先点「填入示例」试用，无需连接云端",12));
            var current=CurrentIndex().Actions.FirstOrDefault(x=>x.Id==slot);
            if(current!=null)Audition(current);
            Subhead(current==null?"描述你想要的变化":"编辑动作  /  "+ActionName(current)+(frame>0?"   ·   第 "+frame+" 帧":""));
            goalBox=Identify(Multiline(requestText,75,3000),"Goal");
            goalBox.TextChanged+=(s,e)=>{
                requestText=goalBox.Text;
                if(proposal!=null){DiscardProposal();answerBox.Clear();feedback.Text="描述已更新，请重新生成。";}
            };
            goalBox.ToolTip=frame>0?"只会修改当前动作的这一帧。":"例如，暖橘毛色，戴一枚蓝色蝴蝶结，单击时伸懒腰。";
            if(options.Cat3D){
                var suggestions=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,0,0,4)};
                foreach(string hint in frame>0?new[]{"再抬头 3 度","尾巴向左 15 度"}:
                    new[]{"生成一个点头动作","生成一个挥爪动作"}){
                    var choice=Cmd(hint,()=>{
                        if(generating!=null)return;
                        goalBox.Text=(frame>0?"第"+frame+"帧，":"")+hint;
                        LocalMotion();
                    },"TryMotion"+suggestions.Children.Count);
                    choice.Margin=new Thickness(0,0,6,0);choice.FontSize=12;
                    choice.ToolTip="用本地指令预览，不会修改原作品";
                    suggestions.Children.Add(choice);
                }
                designBody.Children.Add(suggestions);
            }
            designBody.Children.Add(goalBox);
            var commands=new UniformGrid{Columns=options.Cat3D?2:3,Margin=new Thickness(-3,0,-3,0)};
            generate=Cmd("云端生成",Generate,"Generate",true);
            sampleDesign=Cmd("填入示例",()=>{
                if(options.Cat3D && current!=null){
                    goalBox.Text="第"+Math.Max(1,frame)+"帧，再抬头3度";LocalMotion();return;
                }
                goalBox.Text="单击伸懒腰，增加张望的概率。"+(Feline?"换成橘猫，戴蓝色蝴蝶结。":"");
                answerBox.Text=ExamplePatch(Feline,options.Cat3D);PreviewPatch();
            },"SamplePatch");
            var copy=Cmd("复制任务",()=>{Clipboard.SetText(MakeRequest());feedback.Text="已复制任务，可交给外部 AI。";},"CopyPrompt");
            var local=Cmd("本地指令",LocalMotion,"LocalMotion",!api.HasToken);
            if(!api.HasToken && options.Cat3D)generate.ClearValue(FrameworkElement.StyleProperty);
            local.ToolTip="支持点头、摇尾巴、挥爪、探爪、鞠躬、伸懒腰及按帧调节角度";
            foreach(var b in options.Cat3D?new[]{local,generate,sampleDesign,copy}:new[]{sampleDesign,copy,generate}){b.Margin=new Thickness(3);b.Height=34;commands.Children.Add(b);}
            designBody.Children.Add(commands);
            feedback=Caption("生成后在这里查看改动，确认前只在工坊预览。",13);
            feedback.TextWrapping=TextWrapping.Wrap;feedback.MaxHeight=84;
            designBody.Children.Add(new Border{Background=Color("#FCF4EE"),CornerRadius=new CornerRadius(9),
                Margin=new Thickness(0,15,0,3),Padding=new Thickness(13,11,13,11),Child=feedback});
            var header=new DockPanel{Margin=new Thickness(0,10,0,2)};
            pasteDesign=Cmd("粘贴方案",()=>{
                string value=Clipboard.GetText();
                if(value.Length>65536)throw new InvalidDataException("方案过大。");
                answerBox.Text=value;payload.IsExpanded=true;PreviewPatch();
            },"PasteAnswer");
            DockTo(header,pasteDesign,Dock.Right);
            compareFrame=Cmd("对比原姿态",()=>CompareFrame(!comparingOriginal),"ComparePose");
            compareFrame.Margin=new Thickness(0,0,5,0);
            compareFrame.Visibility=Visibility.Collapsed;
            DockTo(header,compareFrame,Dock.Right);
            answerBox=Identify(Multiline(replyText,108,65536),"Answer");
            answerBox.FontFamily=new FontFamily("Consolas, Microsoft YaHei UI");
            answerBox.TextChanged+=(s,e)=>{replyText=answerBox.Text;DiscardProposal();feedback.Text="修改后请重新预览。";};
            payload=new Expander{Header="高级 · 编辑 JSON",FontSize=13,Foreground=Color("#494B54"),VerticalAlignment=VerticalAlignment.Center};
            header.Children.Add(payload);designBody.Children.Add(header);
            answerBox.Visibility=Visibility.Collapsed;
            payload.Expanded+=(s,e)=>answerBox.Visibility=Visibility.Visible;
            payload.Collapsed+=(s,e)=>answerBox.Visibility=Visibility.Collapsed;
            designBody.Children.Add(answerBox);
            if(replyText!="")payload.IsExpanded=true;
            saveDesign=Cmd("保存到个人库",SaveProposal,"SaveProposal",true);
            keepDesign=Cmd("用于草稿",AcceptProposal,"AcceptProposal");
            saveDesign.IsEnabled=keepDesign.IsEnabled=false;
            var check=Cmd("校验并预览",PreviewPatch,"PreviewPatch");
            Footer(check,keepDesign,saveDesign);
            var footer=designFoot;
            Action advanced=()=>{
                check.Visibility=payload.IsExpanded?Visibility.Visible:Visibility.Collapsed;
                footer.Columns=payload.IsExpanded?3:2;
            };
            payload.Expanded+=(s,e)=>advanced();
            payload.Collapsed+=(s,e)=>advanced();
            advanced();
            Label("DemoLabel").Text=current==null?"当前作品":frame>0?"第 "+frame+" 帧":"动作试播";
            Note("仅「云端生成」会发送描述、动作与配色配置。");
        }
        internal static string ExamplePatch(bool feline,bool model)
        {
            return "{\"Bindings\":{\"Single\":\"stretch\"},\"Weights\":{\"look\":8}"+
                (feline?",\"Body\":\"#D88A43\",\"Coat\":{\"Charm\":\"bow\",\"Collar\":\"#3797D2\"}":"")+
                (model?",\"Clips\":{\"stretch\":[{\"head\":-5},{\"front\":18,\"spine\":-6},{\"head\":9,\"sway\":24},{\"head\":-1}]}":"")+"}";
        }
        void DiscardProposal()
        {
            if(proposal==null)return;
            EndComparison();compareFrame.Visibility=Visibility.Collapsed;
            stage.Change(pet,scene);proposal=null;alternatePreview=null;temporarySource=false;
            keepDesign.IsEnabled=saveDesign.IsEnabled=false;
            var original=CurrentIndex().Actions.FirstOrDefault(x=>x.Id==focusAction);
            if(original!=null)Audition(original);
            else {Play(0);Label("DemoLabel").Text="当前作品";}
        }
        void PreviewPatch()
        {
            try {
                EndComparison();compareFrame.Visibility=Visibility.Collapsed;
                var result=DesignPatch.Parse(pet,options,Sources(),replyText,focusAction,
                    String.IsNullOrWhiteSpace(requestText) && frameTarget==0?"":GoalText());
                if(frameTarget>0 && (result.Frame!=frameTarget || result.Preview!=focusAction))
                    throw new InvalidDataException("已锁定第 "+frameTarget+" 帧，请只调整当前帧。");
                stage.Change(result.Pet);temporarySource=true;proposal=result;
                alternatePreview=null;
                SetInput(false);
                if(NamedMotions.IsCustom(result.Preview)){
                    var entry=NamedMotions.Get(result.Pet,result.Preview);
                    alternatePreview=AuditionOptions(result.Pet,result.Options,entry);
                    Play(RigEditor.PlayId(entry.Base));
                    HighlightMotion(entry.Id);
                    Label("NowPlaying").Text=entry.Name;
                }else{
                    int arrival=Array.IndexOf(ArrivalKeys,result.Preview);
                    int slot=Array.IndexOf(ActionIndex.Slots,result.Preview);
                    Play(arrival>=0?ArrivalIds[arrival]:ActionIndex.PreviewId(Math.Max(0,slot)));
                }
                stage.Render(PreviewOptions,true);
                Label("DemoLabel").Text="方案预览";
                if(result.Frame>0)CompareFrame(false);
                feedback.Foreground=Color("#B94327");feedback.Text=result.Summary;
                feedback.ToolTip=result.Summary;
                saveDesign.IsEnabled=keepDesign.IsEnabled=true;
            }catch(Exception ex){
                DiscardProposal();feedback.Foreground=Color("#A63429");
                feedback.Text="未应用 · "+ex.Message;feedback.ToolTip=feedback.Text;
            }
        }
        void AcceptProposal()
        {
            if(proposal==null)return;
            EndComparison();
            string name=Unique(proposal.Pet.Name),id=proposal.Preview;
            options=proposal.Options;pet=proposal.Pet;pet.Name=name;
            proposal=null;alternatePreview=null;temporarySource=false;dirty=true;index=null;
            Sync();ConfigureActions();Tab(false);UpdateButton();
            Label("PetName").Text=Label("PageTitle").Text=name;
            if(NamedMotions.IsCustom(id) || focusAction==id)InspectById(id);
            Note("已用于新草稿 · 可继续编辑或另存。");
        }
        void SaveProposal()
        {
            if(proposal==null)return;
            var name=AskField("保存 AI 作品","新桌宠名称",Unique(proposal.Pet.Name),32);
            if(name==null)return;
            StoreCopy(name);
        }
        async void Generate()
        {
            if(generating!=null){generating.Cancel();return;}
            if(!api.HasToken){ConfigureAssistant();return;}
            var token=generating=new CancellationTokenSource();
            try {
                string prompt=MakeRequest();var client=api;
                DiscardProposal();
                generate.Content="停止";goalBox.IsReadOnly=answerBox.IsReadOnly=true;
                sampleDesign.IsEnabled=pasteDesign.IsEnabled=configureDesign.IsEnabled=designFoot.IsEnabled=false;
                feedback.Foreground=Color("#B94327");
                feedback.Text="正在生成方案…";
                var answer=await Task.Run(()=>client.Request(prompt,token.Token));
                if(generating!=token || token.IsCancellationRequested)return;
                // Reject malformed model output before displaying raw text or
                // surfacing parser messages that may contain a server response.
                try{DesignPatch.Parse(pet,options,Sources(),answer,focusAction,GoalText());}
                catch(Exception){throw new InvalidDataException("云端回复不是有效方案，请调整描述后重试。");}
                answerBox.Text=answer;PreviewPatch();
            }catch(OperationCanceledException){if(generating==token)feedback.Text="已取消。";}
            catch(Exception ex){if(generating==token){
                feedback.Text=ex is InvalidDataException?ex.Message:"生成失败，请检查接口设置后重试。";
                feedback.Foreground=Color("#A63429");
            }}
            finally{
                if(generating==token){
                    generate.Content="云端生成";generating=null;goalBox.IsReadOnly=answerBox.IsReadOnly=false;
                    sampleDesign.IsEnabled=pasteDesign.IsEnabled=configureDesign.IsEnabled=designFoot.IsEnabled=true;
                }
                token.Dispose();
            }
        }
    }
}
