using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        internal sealed partial class CompanionWorkspace
        {
            static readonly string[] Events={"轻点头部","轻点背部","抚摸头部","抚摸背部","打招呼 · 托盘 / 训练场"};
            readonly Random random=new Random();
            BehaviorRule rule;
            bool branchB;
            List<BehaviorStep> Current {get{return branchB?rule.B:rule.A;}}
            BehaviorRule Rule(string trigger){return book.Rules.First(x=>x.Trigger==trigger);}
            static string EventName(string key){return Events[Array.IndexOf(BehaviorBook.Triggers,key)];}

            void InitializeRules()
            {
                rule=Rule(BehaviorBook.Triggers[0]);
                var list=Find<ComboBox>("Trigger");
                list.ItemsSource=Events;
                list.SelectionChanged+=(s,e)=>{
                    if(loading || list.SelectedIndex<0)return;
                    stage.Reset(false);
                    rule=Rule(BehaviorBook.Triggers[list.SelectedIndex]);
                    branchB=false;
                    ShowRule();
                };
                var toggle=Find<CheckBox>("Enabled");
                toggle.Click+=(s,e)=>{
                    rule.Enabled=toggle.IsChecked==true;
                    UpdateBranch();
                    Changed();
                };
                var slider=Find<Slider>("Chance");
                slider.ValueChanged+=(s,e)=>{
                    if(loading)return;
                    rule.Chance=(int)Math.Round(slider.Value);
                    UpdateBranch();
                    Changed();
                };
                Bind("BranchA",()=>{branchB=false;ShowSteps();});
                Bind("BranchB",()=>{branchB=true;ShowSteps();});
                Bind("AddStep",()=>Append("look",2400));
                Bind("AddWait",()=>Append("wait",300));
                Bind("PlayBranch",()=>PlayRule(rule,branchB,false));
                Bind("Fire",()=>Fire(rule.Trigger));
            }

            void ShowTests()
            {
                var tests=Find<StackPanel>("Tests");
                tests.Children.Clear();
                foreach(string key in BehaviorBook.Triggers){
                    string id=key;
                    var data=Rule(id);
                    var pair=new DockPanel{Margin=new Thickness(0,0,0,7)};
                    var edit=Command("Edit_"+id,"编排",()=>{rule=data;branchB=false;Tab(3);});
                    edit.Margin=new Thickness(6,0,0,0);
                    edit.Width=53;
                    AutomationProperties.SetName(edit,"编排"+EventName(id));
                    DockTo(pair,edit,Dock.Right);
                    var run=Command("Test_"+id,"",()=>Fire(id));
                    run.Padding=new Thickness(11,7,11,7);
                    run.HorizontalContentAlignment=HorizontalAlignment.Stretch;
                    run.IsEnabled=data.Enabled;
                    var lines=new StackPanel();
                    var head=new DockPanel();
                    DockTo(head,Caption(data.Enabled?"B  "+data.Chance+"%":"停用",12),Dock.Right);
                    head.Children.Add(Caption("▷   "+EventName(id),13,true));
                    lines.Children.Add(head);
                    var primary=data.Chance==100?data.B:data.A;
                    var secondary=Caption((data.Chance==100?"B  ":"A  ")+String.Join("  ›  ",primary.Select(t=>Title(t.Action))),12);
                    secondary.Margin=new Thickness(0,3,0,0);
                    lines.Children.Add(secondary);
                    run.ToolTip="A  "+Describe(data.A)+"\nB  "+Describe(data.B);
                    run.Content=lines;
                    AutomationProperties.SetName(run,"试演"+EventName(id));
                    pair.Children.Add(run);
                    tests.Children.Add(pair);
                }
            }
            string Describe(IEnumerable<BehaviorStep> steps)
            {
                return String.Join("  ›  ",steps.Select(x=>Title(x.Action)+" "+(x.Ms/1000d).ToString("0.###")+" 秒"));
            }
            void Fire(string trigger)
            {
                var selected=Rule(trigger);
                if(!selected.Enabled){
                    stage.Explain(EventName(trigger)+" 已停用。请到行为库启用后再试。");
                    return;
                }
                PlayRule(selected,random.Next(100)<selected.Chance,true);
            }
            void PlayRule(BehaviorRule data,bool b,bool sample)
            {
                var steps=b?data.B:data.A;
                string code=b?"B":"A";
                string reason=sample?"抽中 "+code+"（"+(b?data.Chance:100-data.Chance)+"%）":"指定 "+code+" 分支";
                stage.Play(steps,EventName(data.Trigger)+"  /  "+code,reason+"  ·  "+Describe(steps));
            }

            void ShowRule()
            {
                loading=true;
                Find<ComboBox>("Trigger").SelectedIndex=Array.IndexOf(BehaviorBook.Triggers,rule.Trigger);
                Find<CheckBox>("Enabled").IsChecked=rule.Enabled;
                Find<Slider>("Chance").Value=rule.Chance;
                loading=false;
                ShowSteps();
            }
            void UpdateBranch()
            {
                Btn("BranchA").Content="分支 A    "+(100-rule.Chance)+"%";
                Btn("BranchB").Content="分支 B    "+rule.Chance+"%";
                Select(Btn("BranchA"),!branchB);Select(Btn("BranchB"),branchB);
                int total=Current.Sum(x=>x.Ms);
                Label("Total").Text=Current.Count+"/8 步    "+(total/1000d).ToString("0.###")+"/15 秒";
                Btn("AddStep").IsEnabled=Btn("AddWait").IsEnabled=Current.Count<8 && total<=14900;
                Btn("Fire").IsEnabled=rule.Enabled;
                string use=!rule.Enabled?"已停用。仍可手动播放片段或整段。":
                    rule.Trigger=="hello"?"「打招呼」可从托盘或训练场触发。":
                    book.Mode=="interact"?"应用后在桌面触发。":"桌面触发需切换到「互动」模式。";
                Label("RuleHint").Text=use+"  每步 100–5000 毫秒。";
            }
            void Append(string action,int ms)
            {
                int left=15000-Current.Sum(x=>x.Ms);
                if(Current.Count==8 || left<100)return;
                Current.Add(new BehaviorStep(action,Math.Min(left,ms)));
                Changed();
                ShowSteps();
                Btn("AddStep").BringIntoView();
            }
            void Move(int from,int to)
            {
                var list=Current;
                var step=list[from];
                list.RemoveAt(from);
                if(to>=0)list.Insert(to,step);
                Changed();
                ShowSteps();
            }
            Button StepCommand(string id,int i,string glyph,string hint,Action action,bool enabled)
            {
                var command=Command(id+"_"+i,glyph,action);
                command.Margin=new Thickness(3,0,0,0);
                command.Width=28;command.Padding=new Thickness(0);
                command.IsEnabled=enabled;
                command.ToolTip=hint+"第 "+(i+1)+" 步";
                AutomationProperties.SetName(command,(string)command.ToolTip);
                return command;
            }
            // Each row edits one stable step, even while an already-started
            // performance is playing its own immutable copy of the sequence.
            void ShowSteps()
            {
                var rows=Find<StackPanel>("Steps");
                rows.Children.Clear();
                for(int i=0;i<Current.Count;i++)rows.Children.Add(StepRow(i));
                UpdateBranch();
            }
            DockPanel StepRow(int i)
            {
                var step=Current[i];
                var row=new DockPanel{Margin=new Thickness(0,2,0,4)};
                var index=Caption((i+1).ToString("00"),12);
                index.Width=23;
                DockTo(row,index,Dock.Left);
                DockTo(row,StepCommand("Remove",i,"×","删除",()=>Move(i,-1),Current.Count>1),Dock.Right);
                DockTo(row,StepCommand("Down",i,"↓","下移",()=>Move(i,i+1),i+1<Current.Count),Dock.Right);
                DockTo(row,StepCommand("Up",i,"↑","上移",()=>Move(i,i-1),i>0),Dock.Right);
                DockTo(row,StepCommand("Solo",i,"▷","试播",()=>stage.Play(new[]{step},"单步试播","第 "+(i+1)+" 步  ·  "+Describe(new[]{step})),true),Dock.Right);
                var durations=Enumerable.Range(1,50).Select(n=>100*n).Union(new[]{step.Ms}).OrderBy(x=>x).ToList();
                ComboBox ms=null;
                ms=Choice("Time_"+i,durations.Select(n=>n.ToString()).ToArray(),durations.IndexOf(step.Ms),n=>{
                    int next=durations[n];
                    if(next==step.Ms)return;
                    if(Current.Sum(x=>x.Ms)-step.Ms+next>15000){
                        ms.SelectedIndex=durations.IndexOf(step.Ms);
                        stage.Explain("这条分支最多播放 15 秒。请先缩短其他步骤。");
                        return;
                    }
                    step.Ms=next;
                    Changed();UpdateBranch();
                });
                ms.Width=78;
                ms.Margin=new Thickness(5,0,3,0);
                AutomationProperties.SetName(ms,"第 "+(i+1)+" 步时长，毫秒");
                DockTo(row,ms,Dock.Right);
                var actions=BehaviorBook.Playable;
                var select=Choice("Action_"+i,actions.Select(Title).ToArray(),Array.IndexOf(actions,step.Action),n=>{
                    step.Action=actions[n];
                    Changed();
                });
                AutomationProperties.SetName(select,"第 "+(i+1)+" 步动作");
                row.Children.Add(select);
                return row;
            }
        }
    }
}
