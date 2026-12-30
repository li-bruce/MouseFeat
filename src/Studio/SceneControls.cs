using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        internal RigEditor Rig {get; private set;}
        bool locked;
        void SyncKey() {
            double phase=locked && Rig!=null ? 1.0+Rig.Phase : auditionPhase;
            if(phase>0 && stage.Paused)stage.TogglePause();
            if(phase!=stage.RigPhase){
                stage.RigPhase=phase;
                Btn("PauseDemo").Content=phase>0?"播放":"暂停";
            }
        }
        bool updatingRules;
        static readonly string[] Motions=Clips.AllStates;
        void InitChase()
        {
            Btn("RigTab").Click+=(s,e)=>Try(()=>{if(scene==0 && pet.IsMesh)ShowMesh();
                else if(NamedMotions.IsCustom(selectedMotion))ShowRigFor(selectedMotion);
                else if(!OpenJointAction(selectedMotion=="turnRight"?"roll":selectedMotion))ShowRig();});
            Btn("FrameLock").Click+=(s,e)=>{
                locked=!locked;
                Btn("FrameLock").Content=locked?"播放":"定格";
                SyncKey();
                stage.Render(PreviewOptions,true);
            };
            Btn("RuleTab").Click+=(s,e)=>Try(RulesTab);
            Btn("ArrivalLink").Click+=(s,e)=>Try(()=>SelectActivity(true));
            var count=Get<ComboBox>("PortalCount");
            count.ItemsSource=new[]{"3 连击","4 连击","5 连击","6 连击"};
            var boost=Get<Slider>("BoostSlider");
            Get<CheckBox>("EnableBoost").Click+=(s,e)=>ChangeRules();
            Get<CheckBox>("EnablePortal").Click+=(s,e)=>ChangeRules();
            Get<CheckBox>("ChasePlay").Click+=(s,e)=>ChangeRules();
            count.SelectionChanged+=(s,e)=>ChangeRules();
            boost.ValueChanged+=(s,e)=>ChangeRules();
            Btn("FullRules").Click+=(s,e)=>SetRules(true);
            Btn("BasicRules").Click+=(s,e)=>SetRules(false);
            Btn("TestBoost").Click+=(s,e)=>Try(()=>Play(9));
            Btn("TestPortal").Click+=(s,e)=>Try(()=>Play(10));
        }
        void SetRules(bool full)
        {
            options.BoostPercent=full?35:0;
            options.PortalClicks=full?4:0;
            if(scene==0)options.ChasePlay=full;
            ShowRules();
            ExitDisabledPreview();
        }
        void ExitDisabledPreview()
        {
            if((stage.Playing==9 && options.BoostPercent==0) || (stage.Playing==10 && options.PortalClicks==0)){
                Play(scene==0?8:0);
                if(scene!=0)ChaseTip();
            }
        }
        void ChangeRules()
        {
            if(updatingRules || options==null)return;
            options.BoostPercent=Get<CheckBox>("EnableBoost").IsChecked==true?(int)Get<Slider>("BoostSlider").Value:0;
            options.PortalClicks=Get<CheckBox>("EnablePortal").IsChecked==true?3+Get<ComboBox>("PortalCount").SelectedIndex:0;
            if(scene==0)options.ChasePlay=Get<CheckBox>("ChasePlay").IsChecked==true;
            ShowRules();
            ExitDisabledPreview();
        }
        void RulesTab()
        {
            Tab(false);
            Section("RuleTab");
            Panel("Follow").Visibility=Visibility.Collapsed;
            Panel("Rules").Visibility=Visibility.Visible;
            ShowRules();
            if(scene==0)Play(8);
            else ChaseTip();
        }
        void ShowRules()
        {
            updatingRules=true;
            Btn("ArrivalLink").Visibility=Feline?Visibility.Visible:Visibility.Collapsed;
            bool faster=options.BoostPercent>0,portal=options.PortalClicks>0;
            var slider=Get<Slider>("BoostSlider");
            var count=Get<ComboBox>("PortalCount");
            Get<CheckBox>("EnableBoost").IsChecked=faster;
            Get<CheckBox>("EnablePortal").IsChecked=portal;
            slider.IsEnabled=Btn("TestBoost").IsEnabled=faster;
            count.IsEnabled=Btn("TestPortal").IsEnabled=portal;
            slider.Value=faster?options.BoostPercent:35;
            count.SelectedIndex=portal?options.PortalClicks-3:1;
            Label("BoostAmount").Text=faster?"+"+options.BoostPercent+"%":"关闭";
            var enable=Get<CheckBox>("ChasePlay");
            enable.Visibility=scene==0?Visibility.Visible:Visibility.Collapsed;
            enable.IsChecked=options.ChasePlay;
            bool inactive=scene==0 && !options.ChasePlay && (portal||faster);
            Pick(Btn("BasicRules"),!portal&&!faster);
            Pick(Btn("FullRules"),portal&&faster&&!inactive);
            Label("RulePreset").Text=inactive?"互动未开启":portal&&faster?"完整互动":portal||faster?"自定义互动":"基础跟随";
            Label("RuleContext").Text=scene==0?
                (options.ChasePlay?"应用后立即开启互动。两次松开间隔需小于 300 毫秒。":
                    inactive?"勾选上方开关或点「完整」，再应用到桌面。":"基础跟随不触发提速或传送。"):
                "点「保存当前场景」保留规则和道具。需要副本时，打开「场景编辑」另存。";
            if(Sprite(pet)){
                int n=Clips.AllStates.Count(k=>!stage.Info(k).StartsWith("沿用"));
                var titles=new[]{"追赶","提速","传送"};
                string extra=String.Join("、",titles.Where((name,i)=>!stage.Info(Clips.ChaseStates[i]).StartsWith("沿用")));
                Label("RuleCoverage").Text="自绘 "+n+" / 15 组。"+(n==15?"追赶与自由动作已齐全。":extra.Length>0?"含"+extra+"，其余自动补位。":"追赶会沿用已有画稿。");
            }else Label("RuleCoverage").Text=pet.IsMesh?"可在「动作映射」绑定追赶、提速和传送动作。":CustomPicture(pet)?"单张贴纸可直接追赶和传送。若要独立步态，可导入帧图包。":
                scene==2?"鱼群保留各自的游动节奏。":is3D?"可在「关节动画」编辑 15 组通用动作和 "+ActionIndex.FelineSlots.Length+" 组猫咪动作。":"在「作品与道具」可预览追赶和休息动作。";
            updatingRules=false;
        }

        void CloseRig()
        {
            if(Rig==null)return;
            Get<ContentControl>("RigHost").Content=null;
            Get<Border>("RigPanel").Visibility=Visibility.Collapsed;
            Rig=null;editingEntry=null;alternatePreview=null;SetInput(true);
            locked=false; SyncKey(); Btn("FrameLock").Content="定格";
            Label("PetName").Text=pet.Name;
            Get<Border>("Editor").Visibility=Visibility.Visible;
            if(scene==1){
                stage.Change(pet,scene);
                Get<FrameworkElement>("ChaseBar").Visibility=Visibility.Visible;
                Label("PetName").Text=SceneTitle;
                ChaseTip();
                stage.Play(0);
            }
        }
        void ShowRig(){ShowRigFor(null);}
        void ShowRigFor(string id)
        {
            if(Rig!=null && id==editingEntry)return;
            CloseRig();
            if(!is3D || pet.IsMesh)return;
            CloseTools();
            Section("RigTab");SetInput(false);
            var entry=id==null?null:NamedMotions.Get(pet,id);
            if(entry!=null){
                editingEntry=id;
                alternatePreview=AuditionOptions(pet,options,entry);
            }
            options.Cat3D=true;
            SyncView();
            if(scene==1)stage.Change(originals[0],0);
            Get<FrameworkElement>("ChaseBar").Visibility=Visibility.Collapsed;
            Label("PetName").Text=scene==1?SceneTitle:pet.Name;
            Get<Border>("Editor").Visibility=Visibility.Collapsed;
            Get<Border>("RigPanel").Visibility=Visibility.Visible;
            Rig=new RigEditor(win,PreviewOptions.CatRig,json=>{
                var target=PreviewOptions;
                string old=target.CatRig;
                target.CatRig=json;
                SyncKey();
                try{
                    stage.Render(target,true);
                    if(id!=null){NamedMotions.Update(pet,id,json);TouchDraft();}
                }
                catch {target.CatRig=old;throw;}
                Note(id==null?"已更新 3D 预览":"已更新自定义动作，另存后保留在个人库。");
            },name=>Play(RigEditor.PlayId(name)),()=>{if(id==null)Apply();else InspectById(id);});
            ConnectJointEditor();
            if(scene==0)Rig.EditSelectedFrame=()=>StartFrameEdit(id??Rig.SelectedSlot,Rig.SelectedFrame+1);
            Get<ContentControl>("RigHost").Content=Rig.Root;
            if(entry==null){
                Play(0);
                Note("拖动关节调整姿态，拖动空白处旋转骨架。");
                return;
            }
            foreach(var key in new[]{"Motion","RigShape","RigFiles","ResetRig","RigCoverage"})
                ((FrameworkElement)Rig.Root.FindName(key)).Visibility=Visibility.Collapsed;
            var title=(TextBlock)Rig.Root.FindName("CustomTitle");
            title.Text=entry.Name;title.Visibility=Visibility.Visible;
            ((Button)Rig.Root.FindName("ApplyRig")).Content="完成编辑";
            Play(RigEditor.PlayId(entry.Base));
            Rig.PinFrame();
            Label("DemoLabel").Text="自定义";
            Note("独立编辑 · 完成后可复制到目标动作。");
        }
    }
}
