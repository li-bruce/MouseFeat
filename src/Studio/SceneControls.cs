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
            stage.RigPhase=locked && Rig!=null ? 1.0+Rig.Phase : 0;
        }
        bool updatingRules;
        static readonly string[] Motions=Clips.AllStates;
        void InitChase()
        {
            Btn("RigTab").Click+=(s,e)=>Try(()=>{if(scene==0 && pet.IsMesh)ShowMesh();else ShowRig();});
            Btn("DogDemo").Click+=(s,e)=>Try(LoadDog);
            Btn("GlbImport").Click+=(s,e)=>Try(ChooseGlb);
            Btn("RigBack").Click+=(s,e)=>Page(false);
            Btn("FrameLock").Click+=(s,e)=>{
                locked=!locked;
                Btn("FrameLock").Content=locked?"播放":"定格";
                SyncKey();
                stage.Render(options,true);
            };
            Btn("RuleTab").Click+=(s,e)=>Try(RulesTab);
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
            Pick(Btn("FollowTab"),false);
            Pick(Btn("RuleTab"),true);
            Panel("Follow").Visibility=Visibility.Collapsed;
            Panel("Rules").Visibility=Visibility.Visible;
            ShowRules();
            if(scene==0)Play(8);
            else ChaseTip();
        }
        void ShowRules()
        {
            updatingRules=true;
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
                "场景已开启互动。点「场景编辑」可将规则与道具一起另存到本地库。";
            if(Sprite(pet)){
                int n=Clips.AllStates.Count(k=>!stage.Info(k).StartsWith("沿用"));
                var titles=new[]{"追赶","提速","传送"};
                string extra=String.Join("、",titles.Where((name,i)=>!stage.Info(Clips.ChaseStates[i]).StartsWith("沿用")));
                Label("RuleCoverage").Text="自绘 "+n+" / 15 组。"+(n==15?"追赶与自由动作已齐全。":extra.Length>0?"含"+extra+"，其余自动补位。":"追赶会沿用已有画稿。");
            }else Label("RuleCoverage").Text=pet.IsMesh?"可在「3D 动画」绑定追赶、提速和传送动作。":CustomPicture(pet)?"单张贴纸可直接追赶和传送。若要独立步态，可导入帧图包。":
                scene==2?"鱼群保留各自的游动节奏。":"顶部「3D 动画」可编辑墨团的 15 组动作。";
            updatingRules=false;
        }

        void CloseRig()
        {
            if(Rig==null)return;
            Get<ContentControl>("RigHost").Content=null;
            Get<Border>("RigPanel").Visibility=Visibility.Collapsed;
            Rig=null;
            locked=false; SyncKey(); Btn("FrameLock").Content="定格";
            Get<Border>("CatViews").Visibility=Visibility.Visible;
            Label("PetName").Text=pet.Name;
            Get<Border>("Editor").Visibility=Visibility.Visible;
            Pick(Btn("RigTab"),false);Pick(Btn("PetsTab"),true);
            if(scene==1){
                stage.Change(pet,scene);
                Get<FrameworkElement>("Actions").Visibility=Visibility.Collapsed;
                Get<FrameworkElement>("ChaseBar").Visibility=Visibility.Visible;
                Label("PetName").Text=SceneTitle;
                ChaseTip();
                stage.Play(0);
            }
        }
        void ShowRig()
        {
            if(Rig!=null)return;
            Page(false);
            if(!stage.Cat3DAllowed){
                if(dirty || imported || pet.Name!=baseline.Name)
                    throw new InvalidOperationException("请先保存当前作品，或选中墨团后打开 3D 动画。");
                mine=false; Choose(originals[0],false);
            }
            options.Cat3D=true;
            SyncView();
            if(scene==1)stage.Change(originals[0],0);
            Get<FrameworkElement>("Actions").Visibility=Visibility.Visible;
            Get<FrameworkElement>("ChaseBar").Visibility=Visibility.Collapsed;
            Get<Border>("CatViews").Visibility=Visibility.Collapsed;
            Get<TextBlock>("PetName").Text="墨团   ·   3D";
            Get<Border>("Editor").Visibility=Visibility.Collapsed;
            Get<Border>("RigPanel").Visibility=Visibility.Visible;
            Pick(Btn("RigTab"),true);Pick(Btn("PetsTab"),false);
            Rig=new RigEditor(win,options.CatRig,json=>{
                string old=options.CatRig;
                options.CatRig=json;
                SyncKey();
                try{stage.Render(options,true);}
                catch {options.CatRig=old;throw;}
                Note("已更新 3D 预览，点击「应用到桌面」保存，或导出 .rig.json。");
            },name=>Play(Array.IndexOf(Motions,name)),Apply);
            Get<ContentControl>("RigHost").Content=Rig.Root;
            Play(0);
            Note("内置骨架已就绪。选动作调整关节，或载入完整示例。");
        }
    }
}
