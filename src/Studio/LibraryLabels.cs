using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace MouseFeat
{
    // Tags are local annotations. They are not published when sharing a pet.
    internal sealed class LibraryLabels
    {
        readonly string file=Path.Combine(Packs.Root,"labels.json");
        Dictionary<string,string> rows;
        internal LibraryLabels()
        {
            try {
                if(File.Exists(file))
                    rows=new JavaScriptSerializer{RecursionLimit=3}.Deserialize<Dictionary<string,string>>(Packs.ReadText(file,512*1024));
            }catch(Exception ex) {
                if(!(ex is IOException || ex is UnauthorizedAccessException || ex is ArgumentException || ex is InvalidOperationException || ex is InvalidDataException))throw;
                Unreadable=true;
            }
            if(rows==null)rows=new Dictionary<string,string>();
            // Preserve annotations from the retired card until the next tag edit.
            const string legacy="3D:1:builtin:黑猫追激光", current="3D:0:builtin:黑炭";
            if(rows.ContainsKey(legacy) && !rows.ContainsKey(current)){
                rows[current]=rows[legacy];
                rows.Remove(legacy);
            }
        }
        internal bool Unreadable {get;private set;}
        internal static string[] Split(string value)
        {
            return (value??"").Split(new[]{' ',',','，','、','#','\t'},StringSplitOptions.RemoveEmptyEntries)
                .Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        }
        internal string[] Get(string key){return Split(key!=null && rows.ContainsKey(key)?rows[key]:"");}
        internal string[] All(string space)
        {
            return rows.Where(pair=>pair.Key.StartsWith(space+":",StringComparison.Ordinal)).SelectMany(pair=>Split(pair.Value))
                .Distinct(StringComparer.OrdinalIgnoreCase).OrderBy(x=>x).ToArray();
        }
        internal void Set(string key,string value)
        {
            if(Unreadable)throw new InvalidDataException("标签文件无法读取，已保留原文件。");
            var labels=Split(value);
            if(labels.Length>8 || labels.Any(x=>x.Length>12 || x.Any(char.IsControl)))throw new InvalidDataException("最多 8 个标签，每个不超过 12 字。");
            var copy=new Dictionary<string,string>(rows);
            if(labels.Length==0)copy.Remove(key);else copy[key]=String.Join(" ",labels);
            if(new JavaScriptSerializer().Serialize(copy).Length>125000)throw new InvalidDataException("标签库已满。");
            Packs.WriteJson(file,copy);
            rows=copy;
        }
    }

    internal sealed partial class Studio
    {
        readonly LibraryLabels tags=new LibraryLabels();
        bool builtInOnly,updatingFilter;
        string tagFilter="",tagKey;
        void RefreshTags()
        {
            var picker=Get<ComboBox>("TagFilter");
            var items=tags.All(ModeName);
            if(!items.Contains(tagFilter))tagFilter="";
            updatingFilter=true;
            picker.ItemsSource=new[]{"全部标签"}.Concat(items.Select(s=>"# "+s)).ToArray();
            picker.SelectedIndex=Array.IndexOf(items,tagFilter)+1;
            updatingFilter=false;
        }
        void ResetFilters()
        {
            mine=builtInOnly=false;
            tagFilter="";
            RefreshTags();
            Get<TextBox>("Search").Clear();
        }
        void SetLabels(string key)
        {
            var value=AskField("编辑标签","用空格分隔 · 最多 8 个",String.Join(" ",tags.Get(key)),112);
            if(value==null)return;
            tags.Set(key,value);
            RefreshTags();
            if(AtHome)Cards(false);else Note("本机标签已保存。");
        }
        string AskField(string title,string caption,string initial,int length)
        {
            var dialog=new Window{Title=title,Owner=win,ShowInTaskbar=false,WindowStartupLocation=WindowStartupLocation.CenterOwner,
                Width=394,SizeToContent=SizeToContent.Height,ResizeMode=ResizeMode.NoResize,Background=Brushes.White,
                FontFamily=win.FontFamily,FontSize=14,Resources=win.Resources};
            var group=new StackPanel{Margin=new Thickness(24,20,24,22)};
            dialog.Content=group;
            group.Children.Add(new TextBlock{Text=caption,Foreground=Color("#494B54")});
            var input=new TextBox{Text=initial,MaxLength=length,Height=38,Padding=new Thickness(8,6,8,4),
                Margin=new Thickness(0,10,0,18),BorderBrush=Color("#D7D6D1")};
            group.Children.Add(input);
            var buttons=new StackPanel{Orientation=Orientation.Horizontal,HorizontalAlignment=HorizontalAlignment.Right};
            var ok=new Button{IsDefault=true,Content="保存",Style=(Style)win.FindResource("Primary"),Width=88,Margin=new Thickness(8,0,0,0)};
            ok.Click+=(s,e)=>dialog.DialogResult=true;
            buttons.Children.Add(new Button{Content="取消",Width=77,IsCancel=true});buttons.Children.Add(ok);
            group.Children.Add(buttons);
            dialog.Loaded+=(s,e)=>{input.Focus();input.SelectAll();};
            return dialog.ShowDialog()==true?input.Text.Trim():null;
        }

        // A successful save must be easy to find even after a filtered search,
        // an import or a shortcut from the creator. Preview never reaches here.
        void FocusPersonalLibrary()
        {
            ResetFilters();
            mine=true;
            landing=Hub.Library;
            if(studyMode.HasValue)ReleaseStudy();
            Get<ScrollViewer>("Shelf").ScrollToTop();
        }
        void SaveAsCopy()
        {
            if(proposal!=null){SaveProposal();return;}
            if(scene!=0){
                var label=AskField("保存场景","个人场景名称",Get<TextBox>("SceneName").Text,32);
                if(label!=null){Get<TextBox>("SceneName").Text=label;SaveScene();}
                return;
            }
            var proposed=toolPage==ToolPage.Templates?Get<TextBox>("ProjectName").Text.Trim():pet.Name;
            var name=AskField("保存到个人库","新桌宠名称 · 保留原作，不切换桌面",Unique(proposed),32);
            if(name!=null)StoreCopy(name);
        }
        internal void StoreCopy(string name)
        {
            if(NameTaken(name))throw new InvalidDataException("库里已有同名作品，请换一个名字。");
            // Previewing a named motion uses a temporary slot override.
            var settings=proposal!=null?proposal.Options:toolPage==ToolPage.Templates?sampleOptions:options;
            var copy=ProjectProfile.Snapshot(proposal==null?pet:proposal.Pet,settings,name);
            if(File.Exists(Path.Combine(Packs.Folder,"pet-"+name+".pet.json")))throw new InvalidDataException("已有同名文件。");
            var labels=tags.Get(tagKey);
            Packs.Save(copy);
            library.Add(catalog.Remember(copy));
            FocusPersonalLibrary();
            Choose(copy,false);
            if(labels.Length>0)tags.Set(tagKey,String.Join(" ",labels));
            Note("已存入个人库。点「应用到桌面」即可启用。");
        }
    }
}
