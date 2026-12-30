using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        // Listening to a library entry must never replace a live event binding.
        static Options AuditionOptions(Pet source,Options current,NamedMotions.Entry entry)
        {
            var result=current.Copy();
            result.CatRig=NamedMotions.Use(source,entry.Id,current.CatRig,entry.Base);
            return result;
        }

        void InspectById(string id)
        {
            index=null;
            var item=CurrentIndex().Actions.First(x=>x.Id==id);
            InspectAction(item);
            RevealMotion(item);
        }

        void StartNewMotion()
        {
            if(scene!=0 || !options.Cat3D)return;
            string initial=selectedMotion;
            if(NamedMotions.IsCustom(initial))initial=NamedMotions.Get(pet,initial).Base;
            Design(ToolPage.Catalog,"ActionTab","新建动作");
            RestoreStage();
            inspecting=null;
            var slots=CurrentIndex().Actions.Where(x=>x.Slot>=0).ToArray();
            var at=Array.FindIndex(slots,x=>x.Id==initial);
            if(at<0)at=0;
            Subhead("手动创建");
            var name=Identify(Entry("新动作",34),"NewMotionName");
            name.MaxLength=32;
            FieldRow("名称",name,78);
            var baseSlot=Choice("NewMotionBase",slots.Select(ActionName).ToArray(),at,i=>Audition(slots[i]));
            FieldRow("基础姿态",baseSlot,78);
            var group=Choice("NewMotionGroup",ActionIndex.GroupNames,Array.IndexOf(ActionIndex.Groups,"extra"),i=>{});
            FieldRow("放入分类",group,78);
            Action<bool> create=copy=>{
                string slot=slots[baseSlot.SelectedIndex].Id;
                string id=NamedMotions.Add(pet,name.Text,slot,copy?options.CatRig:"",ActionIndex.Groups[group.SelectedIndex]);
                TouchDraft();
                InspectById(id);
                ShowRigFor(id);
            };
            var buttons=new System.Windows.Controls.Primitives.UniformGrid{Columns=2,Margin=new Thickness(-3,5,-3,24)};
            foreach(var b in new[]{Cmd("复制基础关键帧",()=>create(true),"DuplicateKeys"),Cmd("从空白帧开始",()=>create(false),"EmptyKeys",true)}){
                b.Margin=new Thickness(3);b.Height=38;buttons.Children.Add(b);
            }
            designBody.Children.Add(buttons);
            designBody.Children.Add(new Border{Height=1,Background=Color("#E7E6E2")});
            Subhead("用自然语言创作");
            var goal=Identify(Multiline("生成一个点头动作",76,3000),"NewMotionGoal");
            designBody.Children.Add(goal);
            designBody.Children.Add(Cmd("进入 AI 创作  ›",()=>StartInstruction("",goal.Text),"NewAI"));
            Audition(slots[at]);
            name.Focus();name.SelectAll();
            Note("新动作单独存放，可在预览后指定用途。");
        }

        void NamedDetails(ActionIndex.Item item)
        {
            var entry=NamedMotions.Get(pet,item.Id);
            var slots=CurrentIndex().Actions.Where(x=>x.Slot>=0).ToArray();
            var at=Array.FindIndex(slots,x=>x.Id==entry.Base);
            Subhead("3D 关节   ·   "+NamedMotions.Frames(entry.Rig,entry.Base).Length+" 个关键帧");
            designBody.Children.Add(Cmd("编辑关节与关键帧  ›",()=>ShowRigFor(item.Id),"ToJoints",true));
            Subhead("用于桌面互动");
            var destination=Choice("Destination",slots.Select(ActionName).ToArray(),at,i=>{});
            FieldRow("目标动作",destination,86);
            designBody.Children.Add(Cmd("复制到目标并配置事件  ›",()=>{
                var target=slots[destination.SelectedIndex];
                var before=RigEditor.ExportClip(options.CatRig,target.Id);
                if(!String.IsNullOrEmpty(before) && !Confirm("替换「"+ActionName(target)+"」的现有关键帧？"))return;
                options.CatRig=NamedMotions.Use(pet,item.Id,options.CatRig,target.Id);
                TouchDraft();
                InspectById(target.Id);
            },"UseNamed"));
            var remove=Cmd("从草稿移除",()=>{
                if(!Confirm("移除「"+ActionName(item)+"」？已复制的动作不受影响。"))return;
                NamedMotions.Remove(pet,item.Id);TouchDraft();InspectById(entry.Base);
            },"RemoveNamed");
            remove.Margin=new Thickness(0,8,0,0);
            designBody.Children.Add(remove);
        }
    }
}
